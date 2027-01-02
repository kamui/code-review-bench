# Review: scheduler: replace pkg/apis/core/validation dependency with local const (kubernetes/kubernetes#141463)

**Verdict: Approve.** Nothing must change before merge. There is one optional test suggestion, one nit on the commit message, and one pre-existing FYI.

**Reviewed ref:** `review-head` at `d9cf69d74a25a209e79c7061ff86a14ab4b4b634`, range `main...review-head` (merge-base `6bb42350227f0a714f4730165e7ba622c69bd99e`). `git rev-parse HEAD` matched the PR head and `git status --short` was empty before and after every command.

## Context

The change is one commit, 2 files, +7/−7. It removes the scheduler's only import of `k8s.io/kubernetes/pkg/apis/core/validation` by copying `NoteLengthLimit` (1024) into a private `noteLengthLimit` constant in `pkg/scheduler/schedule_one.go`. It also deletes the matching allow-rule from `pkg/scheduler/.import-restrictions`. The stated purpose is to reduce `k8s.io/kubernetes` imports so the scheduler can move to staging.

No behaviour change is intended. `truncateMessage` still cuts the `FailedScheduling` event note to 1024 bytes with a `" ..."` suffix.

## Findings

### Introduced by this change

**Optional:** `pkg/scheduler/schedule_one.go:58-61` — nothing in `pkg/scheduler` pins the copied limit, so a wrong value passes the unit tests. Changing `noteLengthLimit` to 4096 through an overlay left `go test ./pkg/scheduler/` green. On `main` the value was compiler-linked to the server's constant, so no test was needed; now the comment is the only guard. A value above 1024 would make the API server reject long `FailedScheduling` events on `events.k8s.io/v1` (`pkg/apis/core/validation/events.go:183`), which is the failure the truncation exists to prevent. Consider a small table test for `truncateMessage` with inputs of 1024 and 1025 bytes, asserting the 1024-byte result and the `" ..."` suffix. The two existing callers in `schedule_one_test.go:2098` and `:5062` call `truncateMessage` themselves, so they cannot detect this.

**Nit:** the commit message ends with leftover conflict-marker lines (`# Conflicts:` / `#	pkg/scheduler/schedule_one.go`). Drop them so the description stands alone in history. The rest of the message is good: imperative subject, what and why, and the reason a stale copy is safe.

### Pre-existing (not introduced here)

**FYI** (pre-existing): `pkg/scheduler/schedule_one.go:857` — `truncateMessage` slices by byte, so a message with a multi-byte UTF-8 character straddling byte 1020 is cut mid-character and the event note ends in an invalid sequence. `main` has the same slice (`message[:max-len(suffix)]`); this change only renames the operand. No action needed in this PR.

## Five-axis assessment

- **Correctness:** The copied value matches the source (`NoteLengthLimit = 1024`, `pkg/apis/core/validation/events.go:37`) and the truncation logic is otherwise unchanged. The comment's safety argument holds: if the server limit is ever raised, a stale copy only truncates earlier than necessary, and API validation limits are not lowered after release.
- **Readability:** The constant is named consistently with its source, sits in the existing `const` block, and its comment says where it came from and why a copy is safe. Dropping the `max` local also stops shadowing the builtin.
- **Architecture:** This removes a dependency edge rather than relocating it. After the change no package under `pkg/scheduler/...` imports `pkg/apis/core/validation` directly or transitively, including test imports. I found no shared constant in `staging/` that could be reused instead, so a local copy is the right move. Tightening `.import-restrictions` in the same commit prevents the import from coming back.
- **Security:** No new input handling, secrets, auth or dependencies. Not applicable beyond that.
- **Performance:** No effect; a local is replaced by a compile-time constant.

`schedule_one.go` is 892 lines after the change (net +2), still under the ~1000-line inspection signal.

## Tests and verification

The packet carries no record of what the author ran, so the author's verification story is unknown. I ran the following from the clone root with the pinned toolchain and vendored modules:

| Check | Result |
|---|---|
| `go build ./pkg/scheduler/...` | pass |
| `go vet ./pkg/scheduler/` | pass |
| `go run ./cmd/import-boss ./pkg/scheduler/...` | pass (exit 0) with the allow-rule removed |
| `go list -deps ./pkg/scheduler/...` filtered for `pkg/apis/core/validation` | 0 matches; no test imports either |
| `go test ./pkg/scheduler/` | `ok`, 29.7s |

**Mutation experiment.** The execution policy permits overlays in the work directory, so I ran the experiment with `go test -overlay` against mutated copies of `schedule_one.go` kept there. The clone was never modified.

- Inverting the condition the change rewrote (`len(message) <= noteLengthLimit` → `>`) is caught: `TestScheduleOnePodGroup_PodGroupNotFound` panics with `slice bounds out of range [:1020] with length 59` at `schedule_one.go:857`. The catch is incidental (a panic on a short message), not an assertion on truncation.
- Changing the added value (`noteLengthLimit = 1024` → `4096`) stays green. This is the Optional finding above.

**Limits of this evidence:**
- Only the root `pkg/scheduler` package tests were run, since that is the only package with a code change. Subpackages were built but not tested.
- Integration and e2e suites were not run (outside the allowance). A search of `test/integration/scheduler` found no reference to the truncation or the limit, but I did not confirm by execution that no integration test would catch a wrong value.

## Dead code

None identified. `NoteLengthLimit` in `pkg/apis/core/validation/events.go` is still used by event validation (`:183-184`), and the removed import-restriction rule has no remaining users.

## Checklist

### Context
- [x] I understand what this change does and why

### Correctness
- [x] Change matches spec/task requirements
- [x] Edge cases handled (unchanged from base; see pre-existing FYI)
- [x] Error paths handled (none touched)
- [ ] Tests cover the change adequately — copied value is unpinned (Optional)

### Readability
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [x] No unnecessary complexity

### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies (one removed)
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size

### Security
- [x] No secrets in code
- [x] Input validated at boundaries (not applicable; none added)
- [x] No injection vulnerabilities
- [x] Auth checks in place (not applicable)
- [x] External data sources treated as untrusted (not applicable)

### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

### Verification
- [x] Tests pass (`pkg/scheduler` unit package)
- [x] Build succeeds
- [ ] Manual verification done (not applicable)

### Verdict
- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed

The change removes a cross-tree dependency with no behaviour change and enforces that removal in the import restrictions, so it improves code health as it stands. The test suggestion and the commit-message nit are at the author's discretion.
