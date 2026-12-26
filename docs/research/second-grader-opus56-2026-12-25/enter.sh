#!/usr/bin/env bash
# enter.sh ROOT STAGE COMMAND...: run COMMAND in ROOT as December's second passes ran. STAGE, a copy of the round's
# record, is bound over ROOT/bench/grading/current, and the environment, host programs and command profiles are
# December's. No variable of the calling session gets through.
set -euo pipefail
umask 077
root=$1 stage=$2
shift 2
private=$(CDPATH='' cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../../.." && pwd -P)/.local
december=$private/december
installs=$HOME/.local/share/mise/installs
cd "$root"
exec env -i HOME="$HOME" LANG=C.UTF-8 TERM=dumb \
    PATH="$private/client:/usr/local/bin:$installs/go/1.27.5/bin:$installs/bun/1.4.5/bin:/usr/bin:/bin" \
    BENCH_RUNTIME_STORE="$private/runtime" BENCH_DISK_RESERVE_GIB=20 CLAUDE_CODE_DISABLE_FAST_MODE=1 \
    bwrap --bind / / --dev-bind /dev /dev --tmpfs /usr/local/bin \
    --ro-bind /usr/local/bin/node /usr/local/bin/node \
    --ro-bind "$december/host-v1/static/usr/bin/zsh-static" /usr/local/bin/zsh \
    --ro-bind "$december/host-v1/tools/usr/share/zsh" /usr/share/zsh \
    --symlink /usr/local/lib/node_modules/corepack/dist/corepack.js /usr/local/bin/corepack \
    --remount-ro /usr/local/bin \
    --bind "$stage" "$root/bench/grading/current" \
    --ro-bind "$december/main/.local/audit-dec19-v1/grading-commands.v5.diagnostics-v1.json" \
    "$root/bench/policies/grading-commands.v5.json" \
    --chdir "$root" -- "$@"
