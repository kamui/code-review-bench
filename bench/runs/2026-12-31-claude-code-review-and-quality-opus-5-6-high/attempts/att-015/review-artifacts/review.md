## Review: scheduler: replace pkg/apis/core/validation dependency with local const (kubernetes/kubernetes#141463)

**Verdict: Approve.** The change does what it says, with no behavior change. There are no required changes.

**Reviewed ref:** `review-head` at `d9cf69d74a25a209e79c7061ff86a14ab4b4b634`, against `main` at `6bb42350227f0a714f4730165e7ba622c69bd99e`. `git status --short` was empty before and after the test runs.

### Findings

1. **Optional:** `pkg/scheduler/schedule_one.go:857`: no test reaches the truncation branch, so nothing pins the new local constant. A coverage run of `./pkg/scheduler` shows line 857 with 0 hits. The two tests that call `truncateMessage` (`schedule_one_test.go:2098` and `:5062`) use the same helper to build their event text, and never with a message over the limit. The gap existed before this change, but until now the value came from the validation package. With a hand-copied number, a typo or later edit that raised it would pass the suite, and the API server would then reject oversized `FailedScheduling` events. Consider a small table test using literal lengths: 1024 bytes is returned unchanged, and 1025 bytes becomes exactly 1024 bytes ending in `" ..."`. Use the literal 1024, because importing the validation package from the test would break the restriction this PR tightens.

2. **Nit:** commit message of `d9cf69d74a2`: it ends with leftover cherry-pick or rebase text (`# Conflicts:` / `#       pkg/scheduler/schedule_one.go`). Amend it out so it does not land in history.

3. **FYI** (pre-existing, not a regression) `pkg/scheduler/schedule_one.go:838-839`: the truncated message is passed to `Eventf` as the format string, and `recorderImpl.eventf` runs `fmt.Sprintf(note, args...)` on it. Any `%` in a scheduling error is therefore garbled, and the text can grow past the limit after truncation. In a standalone probe of the same logic, `a%3Db` became `a%!D(MISSING)b`, and a message truncated to 1024 bytes came out at 1033, which `legacyValidateEvent` would reject. Passing `"%s", msg` would fix it in a separate change. No action is needed in this PR.

### Five axes

- **Correctness:** The local `noteLengthLimit` is 1024, the same as `validation.NoteLengthLimit` (`pkg/apis/core/validation/events.go:37`). The truncation logic is otherwise unchanged. If the API limit were raised later, the scheduler would only truncate earlier than necessary.
- **Readability:** The comment says where the value comes from and why a copy is safe. Dropping the `max` local also stops shadowing the Go builtin.
- **Architecture:** Nothing under `pkg/scheduler` imports the validation package any more, including tests, so removing its allow rule is right. The package is also gone from the transitive dependencies of `pkg/scheduler`. Duplicating one constant is a fair price for the planned move to staging.
- **Security:** No new input, permissions or dependencies.
- **Performance:** No runtime effect.

**Dead code:** none left behind. `validation.NoteLengthLimit` is still used by event validation.

### Verification

| Check | Result |
|---|---|
| `go test ./pkg/scheduler` | Pass |
| `go test -coverprofile ./pkg/scheduler` | Pass; line 857 not covered |
| `go vet ./pkg/scheduler` | Pass |
| `go run ./cmd/import-boss ./pkg/scheduler/...` | Pass with the tightened rules |
| `go list -deps ./pkg/scheduler` | `pkg/apis/core/validation` absent |
| `gofmt -l` on the changed Go file | Clean |

**Not done:**
- The skill's condition-inversion experiment was skipped, because the task does not explicitly permit testing a mutated copy. Finding 1 rests on coverage data and reading the tests.
- Scheduler subpackage tests, integration tests and the full Kubernetes suite were not run.
- The packet does not say what testing the author did.

### Merge recommendation

- [x] **Approve**: ready to merge. The optional test and the commit message cleanup are at the author's discretion.
- [ ] **Request changes**
