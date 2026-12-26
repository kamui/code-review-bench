#!/usr/bin/env bash
# pass.sh authorize|left|launch|status|stop|meters PART: run one part of the test under a weekly watchdog.
#
# `left` prints what the cap leaves for the batches of the part's plan, or of the plan given after PART.
# `authorize` writes a stage 2 part's authorization with that. resume.sh does it for stage 1.
# `launch` starts `bench-tools evaluator-audit second-pass launch` and reads the plan's meters every two minutes until
# it ends. The tool reads them only before a launch and compares the rounded percentage, so it starts no session from
# half a point below its own stop. At week_stop percent of the unrounded week, on `stop`, or when this script ends early, the watchdog stops this
# part's running sessions until the launcher has ended.
set -euo pipefail
shopt -s nullglob
# week-limit.v1.md: 99% until the week resets on 2026-12-26 at 09:00 UTC.
WEEK_RESET=$(date -u -d 2026-12-26T09:00:00Z +%s)
week_stop() { if [ "$(date -u +%s)" -lt "$WEEK_RESET" ]; then echo 99; else echo 95; fi; }
READ_SECONDS=120
here=$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
private=$(CDPATH='' cd -- "$here/../../.." && pwd -P)/.local
CAP_USD=130
usage() { echo "usage: pass.sh authorize|left|launch|status|stop|meters r3b|last|r1|r2" >&2; exit 2; }
action=${1:-} part=${2:-}
case $part in
    r3b) root=$private/roots/main state=.local/second-dec21-main-r3b-v1 config=$(cd "$here" && ls stage1.config.v*.json | sort -V | tail -n 1) ;;
    last) root=$private/roots/last state=.local/second-dec19-v1 config=stage2.last.config.v1.json ;;
    r1) root=$private/roots/main state=.local/second-dec19-v1 config=stage2.r1.config.v1.json ;;
    r2) root=$private/roots/main state=.local/second-dec20-main-round2-v1 config=stage2.r2.config.v1.json ;;
    *) usage ;;
esac
config=docs/research/$(basename "$here")/$config
tool=$(readlink -f "$private/runtime/bench-tools/launcher")
control=$root/$state/watchdog
authorization=$(jq -r .authorization.path "$here/$(basename "$config")")
enter() { "$here/enter.sh" "$root" "$private/stage/$part" "$tool" "$@"; }
second_pass() { enter evaluator-audit second-pass "$@" --config "$config"; }
read_meters() {
    timeout 40 "$here/enter.sh" "$root" "$private/stage/$part" "$tool" subscription-meters read \
        --clients "{\"claude\": {\"path\": \"$private/client/claude\", \"version\": \"2.1.358\"}}"
}
note() { printf '%s  %s\n' "$(date -u +%FT%TZ)" "$*" | tee -a "$control/watchdog.log"; }
stop_sessions() {
    # A session still being prepared starts later, so this repeats until the launcher ends. A launcher that has no
    # driver running is only waiting, for a usage window or the sign-in, and is stopped itself.
    local idle=0
    while kill -0 "$launcher" 2>/dev/null; do
        pkill -TERM -f -- "grade dispatch --work $root/$state/workspaces/" || true
        if pgrep -f -- "second-pass run --root $root " >/dev/null; then idle=0; else idle=$((idle + 1)); fi
        if [ "$idle" -ge 3 ]; then
            pkill -TERM -f -- "second-pass launch --authorization $authorization --config $config" || true
        fi
        sleep 3
    done
}

left() {
    # The driver charges a plan only for its own batches. Every other attempt of the test comes off the one cap here,
    # by the driver's rule: its price, or its reservation while it has none and its session may have started.
    local own attempt batch charge
    own=$(jq -r '.order[] | (.run | split("/") | last) + "/" + .target' "$1")
    for attempt in "$private"/roots/*/.local/second-*/queue/attempts/*/*/attempt-*; do
        [ -e "$attempt/reservation.json" ] || continue
        batch=${attempt#"$root/$state/queue/attempts/"}
        if [ "$batch" != "$attempt" ] && grep -qxF -- "${batch%/*}" <<<"$own"; then continue; fi
        charge=null
        if [ -e "$attempt/work/dispatch.json" ]; then charge=$(jq .usage.high "$attempt/work/dispatch.json"); fi
        if [ "$charge" = null ] && { [ -e "$attempt/work/home" ] || [ -e "$attempt/work/dispatch.json" ]; }; then
            charge=$(jq .maxBudgetUsd "$attempt/reservation.json")
        fi
        echo "$charge"
    done | jq -s --argjson cap "$CAP_USD" '(($cap - (map(. // 0) | add // 0)) * 100 | floor) / 100'
}

case $action in
    left) left "${3:-$root/$(jq -r .plan "$here/$(basename "$config")")}" ;;
    authorize)
        [ "$part" != r3b ] || { echo "resume.sh authorizes stage 1" >&2; exit 2; }
        cap=$(left "$root/$(jq -r .plan "$here/$(basename "$config")")")
        jq --argjson cap "$cap" '.authorization.approval.capUsd = $cap' "$here/$(basename "$config")" >"$root/$config"
        cp "$here/approval.md" "$here/cache-root.v2.md" "$root/$(dirname "$config")/"
        second_pass authorize
        ;;
    meters) read_meters ;;
    status)
        second_pass launch-status
        if [ -f "$control/watchdog.log" ]; then
            printf '\nWatchdog:\n'
            tail -n 5 "$control/watchdog.log"
        fi
        ;;
    stop)
        mkdir -p "$control"
        touch "$control/stop"
        echo "asked the watchdog to stop; it acts within a minute"
        ;;
    launch)
        if [ "$(date -u +%s)" -ge "$WEEK_RESET" ] && [ "$(jq .authorization.quotaStopPercent "$here/$(basename "$config")")" -gt 94 ]; then
            echo "the higher weekly limit ended with the week; authorize the next version with resume.sh" >&2
            exit 2
        fi
        mkdir -p "$control"
        exec 9>"$control/lock"
        flock -n 9 || { echo "a watchdog already runs for $part" >&2; exit 1; }
        rm -f "$control/stop"
        second_pass launch --authorization "$authorization" 9>&- &
        launcher=$!
        trap 'note "the watchdog is ending; stopping any running session"; stop_sessions' EXIT
        note "watching launcher $launcher"
        next=0
        while kill -0 "$launcher" 2>/dev/null; do
            if [ -e "$control/stop" ]; then
                note "asked to stop; stopping this part's sessions"
                stop_sessions
                break
            fi
            if [ "$SECONDS" -ge "$next" ]; then
                next=$((SECONDS + READ_SECONDS))
                if week=$(read_meters 9>&- | jq -er '.claude.seven_day | .utilization_precise // .utilization'); then
                    stop=$(week_stop)
                    if jq -en --argjson week "$week" --argjson stop "$stop" '$week >= $stop' >/dev/null; then
                        note "the week is at $week%, at or over $stop%; stopping this part's sessions"
                        stop_sessions
                        break
                    fi
                else
                    note "the meters could not be read; the tool starts no session without a reading"
                fi
            fi
            sleep 5
        done
        trap - EXIT
        code=0
        wait "$launcher" || code=$?
        note "the launcher ended with exit code $code"
        exit "$code"
        ;;
    *) usage ;;
esac
