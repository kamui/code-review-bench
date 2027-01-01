# Code Review: kubernetes/kubernetes#141463 — scheduler: replace pkg/apis/core/validation dependency with local const

**Reviewed ref:** `d9cf69d74a25a209e79c7061ff86a14ab4b4b634` (branch `review-head`), clean checkout (`git status --short` empty), range `main...review-head` (base `6bb42350227f0a714f4730165e7ba622c69bd99e`).

**Change:** 2 files, +7/−7.
- `pkg/scheduler/schedule_one.go`: removes the import of `k8s.io/kubernetes/pkg/apis/core/validation`; adds `noteLengthLimit = 1024` (with comment) to the existing const block; `truncateMessage` uses the local constant instead of `validation.NoteLengthLimit`.
- `pkg/scheduler/.import-restrictions`: removes the allowlist entry for `^k8s[.]io/kubernetes/pkg/apis/core/validation$`.

## Context

The scheduler's `.import-restrictions` file is an allowlist that forbids `k8s.io/kubernetes` imports outside a short list. This change removes the one use of `pkg/apis/core/validation` and, correspondingly, its allowlist entry. Intent: stop the scheduler depending on API validation code for a single constant.

## Verification performed

- **Value equivalence:** `pkg/apis/core/validation/events.go:37` defines `NoteLengthLimit = 1024`. The local constant matches. Truncation logic is otherwise unchanged (`len` check, `" ..."` suffix, `max-len(suffix)` slice, now expressed with `noteLengthLimit`). No behavior change.
- **No remaining references:** `grep` over `pkg/scheduler` finds no non-comment import of `pkg/apis/core/validation`; the remaining matches are comments in other files. The allowlist removal is therefore consistent.
- **Compile and focused tests:** `go vet ./pkg/scheduler/` (compiles package and test files) passed with no output. `go test -count=1 -run 'TestTruncate|TestSchedulerScheduleOne$|TestScheduleOneWithPodFailure' ./pkg/scheduler/` passed (`ok`, 18.2s). Note: no test named `TestTruncate*` exists; the pattern matched whatever tests it matched, and I did not enumerate them.
- **Tree integrity:** The clone was not modified; no scratch files were written into it.

## Findings

No Critical or Required (unprefixed) issues. The change is a behavior-preserving dependency cleanup.

**Consider:** The only test that exercises `truncateMessage` with long input is indirect (failure-event tests in `schedule_one_test.go` at ~2098 and ~5062 call it but do not assert the truncated length). Before this change the scheduler read the validation package's constant directly, so a wrong value was impossible. Now that `noteLengthLimit` is an independent literal, nothing checks it against the API limit or pins the truncation boundary, and a small unit test asserting that a 1025-byte message is truncated to exactly 1024 bytes ending in `" ..."`, and that a 1024-byte message is returned unchanged, would pin the value and the boundary. Anchor: `pkg/scheduler/schedule_one.go:852`.

**FYI:** The constant is now a copy of `validation.NoteLengthLimit`. The comment argues the limit cannot drop below a released version, which is what keeps the copy safe; if the API limit is ever raised, the scheduler will silently keep truncating at 1024. That is acceptable for a scheduler-side cap, but a future reader should know the two are intentionally decoupled. Anchor: `pkg/scheduler/schedule_one.go:58`.

**Pre-existing (not introduced by this change):** `truncateMessage` slices by bytes (`message[:noteLengthLimit-len(suffix)]`), so it can split a multi-byte UTF-8 rune and emit invalid UTF-8 in the event message. The API validation counts bytes as well, so the limit semantics are consistent, and the JSON encoder substitutes U+FFFD rather than failing. Out of scope for this PR; noted for awareness only. Anchor: `pkg/scheduler/schedule_one.go:857`.

## Limitations

- **Mutation / condition-inversion experiment: not performed.** The execution policy permits scratch work in the private work directory and overlays, but does not explicitly authorize testing a disposable copy of the repository. The test-sufficiency judgment above is therefore from reading, not from a mutation run.
- **Import-restriction verifier not run.** The `.import-restrictions` check (the repo's import-boss verification) is a repo-wide tool outside the focused-command allowance; the allowlist change was verified by reading and grep only.
- **Full `pkg/scheduler` test suite not run** (the focused subset above only).

## Axis summary

1. **Correctness:** Pass. Constant value matches; truncation logic unchanged.
2. **Readability & Simplicity:** Pass. Intermediate `max` variable removed; the local constant is documented.
3. **Architecture:** Pass. Removes a scheduler→API-validation dependency and matches the allowlist's intent. Duplication of one constant is the trade-off (see FYI).
4. **Security:** No new surface.
5. **Performance:** No impact.

## Merge recommendation

**Approve.** The change definitely improves code health: it removes an unnecessary cross-package dependency with no behavior change and passes the focused compile and test checks. The only suggestion (a boundary test) is optional and can follow in a separate change.
