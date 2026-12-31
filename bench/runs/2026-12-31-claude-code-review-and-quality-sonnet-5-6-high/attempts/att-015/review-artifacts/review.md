## Review: scheduler: replace `pkg/apis/core/validation` dependency with local const (kubernetes/kubernetes#141463)

**Verdict: Approve.** The change drops the import without changing behavior. Nothing below is required.

**Reviewed ref:** `review-head` = `d9cf69d74a25a209e79c7061ff86a14ab4b4b634`, against merge-base `main` = `6bb42350227f0a714f4730165e7ba622c69bd99e`. The checkout was clean and at that head before testing, and clean afterward.

### Findings

**Optional:** (pre-existing test gap) `pkg/scheduler/schedule_one.go:852-857`: no test fails if `truncateMessage` stops truncating. I replaced `len(message) <= noteLengthLimit` with `len(message) >= 0` in an overlay copy, and `go test ./pkg/scheduler/` still passed. Add a `TestTruncateMessage` with two cases: a message of exactly `noteLengthLimit` bytes comes back unchanged, and one of `noteLengthLimit+1` bytes comes back `noteLengthLimit` bytes long, ending in `" ..."`. Assert the literal 1024 as well, so an accidental edit to the local copy is caught.

**Nit:** the commit message of `d9cf69d74a2` ends with a leftover `# Conflicts:` / `#	pkg/scheduler/schedule_one.go` block. Remove it before merge so it doesn't land in history.

**FYI** (pre-existing) `pkg/scheduler/schedule_one.go:857`: the truncation slices by bytes, so it can cut a multi-byte rune in half and leave invalid UTF-8 before the `" ..."` suffix. This needs an over-long error message with non-ASCII text at the cut. The change doesn't alter this behavior, and no action is needed here.

### Five axes

- **Correctness:** the local `noteLengthLimit = 1024` matches `NoteLengthLimit` at `pkg/apis/core/validation/events.go:37`. `truncateMessage` produces the same output as before. No other import of core validation remains under `pkg/scheduler`.
- **Readability:** the comment says where the value comes from and why a copy is safe. Removing the local `max` also stops it shadowing the builtin.
- **Architecture:** this removes a `k8s.io/kubernetes` dependency, in line with the stated move to staging. The matching allow rule is removed from `.import-restrictions`, so the catch-all rule now forbids re-adding the import. The duplicated constant is a reasonable cost: API limits can be loosened but not tightened compatibly, so a stale copy only truncates more than necessary.
- **Security:** no new input handling, dependencies or permissions.
- **Performance:** no runtime change.

### Verification

| Check | Result |
|---|---|
| `go build ./pkg/scheduler/... ./cmd/kube-scheduler/...` | passed |
| `go run ./cmd/import-boss ./pkg/scheduler/...` | passed |
| `gofmt -l pkg/scheduler/schedule_one.go` | no output |
| `go test ./pkg/scheduler/` | passed |
| Same tests, condition inverted to `>` | failed as expected (slice-bounds panic) |
| Same tests, truncation disabled | **passed** (see the Optional item) |

Both mutations ran on copies in the private work directory through `go test -overlay`; the clone was not modified.

**Not run:** tests in `pkg/scheduler` subpackages and integration tests. The new constant is unexported and used only in the root package. The packet gives no author test results, and I did not check CI.
