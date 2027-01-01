## Review: scheduler: replace pkg/apis/core/validation dependency with local const (kubernetes/kubernetes#141463)

**Verdict: Approve.** No Critical or Required findings. One optional test suggestion, one nit on the commit message, one pre-existing FYI.

**Reviewed ref:** `review-head` at `d9cf69d74a25a209e79c7061ff86a14ab4b4b634`, compared with its merge-base `main` at `6bb42350227f0a714f4730165e7ba622c69bd99e`. `git status --short` was empty and `git rev-parse HEAD` matched the PR head before the first command and after the last one. The clone was not modified.

### Context

One commit, 2 files, +7/−7:

- `pkg/scheduler/schedule_one.go` drops the import of `k8s.io/kubernetes/pkg/apis/core/validation`, which was used only for `NoteLengthLimit`, and adds a local `noteLengthLimit = 1024` used by `truncateMessage`.
- `pkg/scheduler/.import-restrictions` removes the allow-rule for that package, so the import cannot come back unnoticed.

The stated goal is to reduce `k8s.io/kubernetes` imports in `pkg/scheduler` ahead of a move to staging. No behaviour change is intended, and none was found.

### Findings

1. **Optional:** `pkg/scheduler/schedule_one.go:58-61` — nothing pins `noteLengthLimit` or the over-limit branch of `truncateMessage` (`pkg/scheduler/schedule_one.go:852-858`). With the constant changed to 2048 through a Go overlay, the focused `./pkg/scheduler/` tests still pass. Inverting `len(message) <= noteLengthLimit` is caught, but only by a slice-bounds panic on short messages, not by an assertion on truncated output. The gap predates this change (`main` has no such test either), but until now the value was the API server's own constant by reference; after it, this literal is the only thing keeping scheduler event notes within the limit. If it is ever raised above 1024, the API server rejects `FailedScheduling` events with long notes and they are not recorded. Missing test case: a table test for `truncateMessage` with inputs of 1024 bytes, 1025 bytes and a few thousand bytes, asserting the first is returned unchanged and the others come back exactly 1024 bytes long ending in ` ...`.

2. **Nit:** commit message of `d9cf69d74a2` — the body ends with leftover conflict-resolution lines (`# Conflicts:` / `#	pkg/scheduler/schedule_one.go`). They say nothing about the change and will stay in history; drop them when the commit is next amended. The subject line and the rest of the body (what changes, why a stale copy is safe, the move-to-staging goal) are fine.

3. **FYI (pre-existing, not introduced by this change):** `pkg/scheduler/schedule_one.go:839` — the truncated `msg` is passed to `Eventf` as the format string, and client-go runs `fmt.Sprintf(note, args...)` on it (`staging/src/k8s.io/client-go/tools/events/event_recorder.go:74`). A `%` in a scheduling error message is therefore expanded into `%!x(MISSING)`-style text after truncation, which garbles the note and can push it past the 1024 bytes the new comment says the scheduler stays within. Passing `"%s", msg` would close it. The line is identical on `main`; no action is needed for this PR.

### Five-axis assessment

- **Correctness:** The local value equals `validation.NoteLengthLimit` (`pkg/apis/core/validation/events.go:37`, still 1024), and `truncateMessage` is otherwise unchanged, so output is byte-for-byte the same as on `main`. No other file under `pkg/scheduler`, including tests, imports the validation package, so removing the allow-rule breaks nothing. The comment's claims hold: the API server enforces this limit on new-style event messages (`events.go:183`), and a stale lower copy only truncates earlier than necessary.
- **Readability:** The constant is named after its source and the comment states where it comes from and why a copy is safe. Replacing the local `max` variable (which shadowed the builtin) with the constant is a small improvement.
- **Architecture:** Dependencies move in the intended direction. At head, `go list -deps ./pkg/scheduler` no longer contains `pkg/apis/core/validation` at all, directly or transitively; the remaining non-scheduler `k8s.io/kubernetes` packages are `pkg/features`, `pkg/api/v1/pod`, `pkg/apis/core`, `pkg/apis/core/helper`, `pkg/apis/core/v1/helper` and `pkg/apis/scheduling`. No exported equivalent of the limit exists in staging, so a local copy is the reasonable choice rather than a near-duplicate of a canonical helper.
- **Security:** No input handling, authorization or secrets are touched. No new dependency is added; one is removed.
- **Performance:** No effect. A constant replaces a constant.

### Tests and verification

The change adds no tests, and the commit message names none that were run. The packet carries no CI results, so the author's verification story could not be checked beyond what was run here, all at the reviewed ref:

| Check | Result |
|---|---|
| `go vet ./pkg/scheduler/` | Passed |
| `go run ./cmd/import-boss ./pkg/scheduler/...` (includes test files) | Passed with the allow-rule removed |
| `go test ./pkg/scheduler/ -count=1 -run 'TestScheduler\|TestHandleSchedulingFailure\|TestScheduleOne\|TestPodGroupCycle\|TestPreferNominatedNode'` | Passed (22.6s) |
| Mutation A: `len(message) <= noteLengthLimit` inverted to `>` | Caught: `TestScheduleOnePodGroup_PodGroupNotFound` panics with `slice bounds out of range [:1020] with length 59` |
| Mutation B: `noteLengthLimit` changed from 1024 to 2048 | **Survived**: the same test run passes (finding 1) |

The mutations were applied with `go test -overlay`, using mutated copies of `schedule_one.go` kept in the private work directory; the file in the clone was never edited. Only the focused subset above was run, not the full `pkg/scheduler` package or the wider Kubernetes suite, and the whole tree was not built.

### Dead code

None identified. `validation.NoteLengthLimit` is still used by the validation package itself, and the removed import-restriction entry has no remaining users.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements
- [x] Edge cases handled (unchanged from `main`)
- [x] Error paths handled (unchanged from `main`)
- [ ] Tests cover the change adequately — truncation above the limit is untested (pre-existing gap, finding 1, optional)

#### Readability
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [x] No unnecessary complexity

#### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size (`schedule_one.go` is 892 lines at head; this change adds 2 net lines)

#### Security
- [x] No secrets in code
- [x] Input validated at boundaries (not affected)
- [x] No injection vulnerabilities
- [x] Auth checks in place (not affected)
- [x] External data sources treated as untrusted (not affected)

#### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

#### Verification
- [x] Tests pass (focused subset listed above)
- [x] Build succeeds (`go vet` type-checked `./pkg/scheduler/` and its tests; full tree not built)
- [ ] Manual verification done (not applicable)

#### Verdict
- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed
