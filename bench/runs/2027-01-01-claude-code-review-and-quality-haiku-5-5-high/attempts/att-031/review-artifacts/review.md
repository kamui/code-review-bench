# Review: kubernetes/kubernetes#141463 — scheduler: replace pkg/apis/core/validation dependency with local const

**Reviewed ref:** `d9cf69d74a25a209e79c7061ff86a14ab4b4b634` (`review-head`, clean checkout, `git status --short` empty before and after the review). Range: `main...review-head` (1 commit, 2 files, +7/−7).

**Verdict:** Approve. Ready to merge.

## Findings

**Nit:** The commit message carries a leftover `# Conflicts:` block (`#	pkg/scheduler/schedule_one.go`) from a cherry-pick or merge. Strip it when the commit is rewritten so it does not sit in history.

**Optional:** (pre-existing) Nothing pins `truncateMessage` at its limit. `pkg/scheduler/schedule_one.go:852` has no boundary test for a 1024-byte message passing through unchanged, a 1025-byte message truncating to 1024 with the ` ...` suffix, or the suffix arithmetic. The two call sites in `schedule_one_test.go` (around lines 2098 and 5062) only pass messages through. The change makes the constant a local copy, so a divergence from the API value would go unnoticed. Suggested fix: add a table test in `schedule_one_test.go` for lengths 1024 and 1025 and a long input, asserting `len(result) == 1024` and the suffix. A test cannot assert equality with `validation.NoteLengthLimit` because the import restriction forbids that import, so the equality rests on the comment at `schedule_one.go:58-60`.

**FYI:** The comment at `pkg/scheduler/schedule_one.go:58-60` justifies the copy by saying API limits "will never become lower than an already released version." That is a policy assumption, and nothing in the code enforces it. It is sound: if the API lowered the limit, scheduler messages of 1024 bytes would be rejected by the API. No change requested.

## Checked, no issue found

- **Behavior unchanged:** base `validation.NoteLengthLimit` is `1024` (`pkg/apis/core/validation/events.go:37`). The local `noteLengthLimit = 1024` matches, and the truncation arithmetic is the same.
- **Import restriction:** the `.import-restrictions` rule for `pkg/apis/core/validation` is removed, and no code in `pkg/scheduler` still imports that package. The three remaining textual mentions are in comments only (`nodeallocatabledynamicresources.go:403,531`, `validation_pluginargs.go:100`).
- **Rename:** `max` becomes `noteLengthLimit`, which also removes shadowing of the Go builtin `max`.
- **Size and description:** 7 lines changed in one logical change. The subject line is informative.

## Verification

- `go build ./pkg/scheduler/` with the focused toolchain: exit 0.
- `go test -count=1 -run TestNoSuchTestXYZ ./pkg/scheduler/`: the test binary compiles (exit 0). No tests were run.
- `go run ./cmd/import-boss ./pkg/scheduler/...`: exit 0, no output, no violations.
- Tree unchanged: `git rev-parse HEAD` matches the packet head, and `git status --short` is empty after every command.

## Limitations

- **Condition-inversion experiment not performed.** The review task did not explicitly permit mutating a disposable copy, so no inversion was run. The missing boundary test above is therefore based on reading the tests, not on a mutation run.
- **Unit tests not run.** Only the build and the import-boss check were run. The scheduler test suite was not executed, which is outside the focused-command allowance.
- No review workers were started; the diff is small enough to review directly.

## Merge recommendation

**Approve.** No Critical or Required items. The only suggested follow-up, the boundary test, is optional and pre-existing, and the commit-message cleanup is a nit.
