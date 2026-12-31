## Review: scheduler: replace pkg/apis/core/validation dependency with local const (kubernetes/kubernetes#141463)

**Verdict: Approve.** There are no Critical or Required findings, and I found no regressions. One optional suggestion and one nit follow.

**Reviewed ref:** `review-head` at `d9cf69d74a25a209e79c7061ff86a14ab4b4b634`, against `main` at `6bb42350227f0a714f4730165e7ba622c69bd99e`. The checkout was clean before and after the review.

### Context

`pkg/scheduler` imported `k8s.io/kubernetes/pkg/apis/core/validation` only for `NoteLengthLimit`. The change copies that value (1024) into a private constant and removes the matching allowance from `pkg/scheduler/.import-restrictions`. This is a step towards moving the scheduler to staging, and no behavior change is intended.

### Findings

#### 1. Truncation limit has no direct test

**Optional:** `pkg/scheduler/schedule_one.go:58-61, 852-858`: no test asserts what `truncateMessage` returns. The two test references (`schedule_one_test.go:2098` and `:5062`) only call it inside mock failure handlers. This gap already exists in the base, but it matters slightly more now. The limit used to come from the validator itself, and now it is a hand-maintained number. If someone raised it above 1024 by mistake, the API server would reject long `FailedScheduling` events (`pkg/apis/core/validation/events.go:183`), and no scheduler unit test would fail. A small table test would cover it: a 1024-byte message is returned unchanged, and a 1025-byte message comes back as exactly 1024 bytes ending in `" ..."`. Use the literal 1024 in the test rather than `noteLengthLimit`, so that it pins the value.

#### 2. Leftover conflict marker in the commit message

**Nit:** Commit message of `d9cf69d74a2`: the body ends with a leftover `# Conflicts:` / `#	pkg/scheduler/schedule_one.go` block from a rebase or cherry-pick. Amend the commit to remove it so it does not enter permanent history. The rest of the message is clear and explains why the change is being made.

### Five axes

- **Correctness:** The local value matches `NoteLengthLimit` (`pkg/apis/core/validation/events.go:37`), and both sides measure length in bytes. The comparison and slicing are otherwise unchanged. The comment's safety argument holds: if the API limit is later raised, the scheduler only truncates earlier than it needs to.
- **Readability:** The constant's comment names its source and explains why a copy is safe. Removing the local `max` also stops shadowing the Go builtin.
- **Architecture:** Duplicating one constant is justified here because it removes a large internal dependency. The import restriction is tightened in the same change, so the import cannot return unnoticed. No orphaned code remains.
- **Security:** No new inputs, permissions or dependencies.
- **Performance:** No runtime effect. `kube-scheduler` links 17 fewer packages.

One indirect effect needed checking. The scheduler no longer links `pkg/apis/core/v1`, whose `init` registers defaulting functions on the shared core `SchemeBuilder`. I compared client-go scheme defaulting of a Pod inside the `kube-scheduler` package on base and head. Neither applied defaults, so the result is the same.

### Verification

| Check | Result |
|---|---|
| `go build ./cmd/kube-scheduler` | Pass |
| `go vet ./pkg/scheduler`, `gofmt` on the changed Go file | Pass |
| `import-boss` on `./pkg/scheduler/...` with the tightened rules | Pass |
| Direct imports of `core/validation` under `pkg/scheduler`, including tests | None |
| `go test ./pkg/scheduler/` | Pass |
| `go test` on `cmd/kube-scheduler/app` and `app/options` | Pass |

**Limitations**
- I did not run the condition inversion experiment, because the task does not explicitly permit testing a disposable copy. The change also adds no new condition to invert. Finding 1 comes from reading the test references.
- I did not run the full Kubernetes test suite or the integration tests, which are outside the allowance. I also did not run the unit tests of the `pkg/scheduler` subpackages, which do not depend on the changed package.
- The packet does not say what testing the author did.

### Merge recommendation

- [x] **Approve**: ready to merge. Neither finding blocks it.
- [ ] **Request changes**
