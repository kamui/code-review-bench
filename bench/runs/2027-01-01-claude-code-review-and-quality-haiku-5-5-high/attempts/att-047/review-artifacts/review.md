# Review: kubernetes/kubernetes#141463 — replace the scheduler's core-validation import with a local constant

**Reviewed ref:** `review-head` = `d9cf69d74a25a209e79c7061ff86a14ab4b4b634` (checkout clean, `git status --short` empty, HEAD matches the PR head).
**Range:** `main...review-head` (base `6bb42350227f0a714f4730165e7ba622c69bd99e`), 2 files, +7/−7:
- `pkg/scheduler/schedule_one.go`
- `pkg/scheduler/.import-restrictions`

## Summary

Behavior-preserving. The new `noteLengthLimit = 1024` equals `validation.NoteLengthLimit` (`pkg/apis/core/validation/events.go:37`), `truncateMessage` is otherwise unchanged, and the `.import-restrictions` entry for `pkg/apis/core/validation` is removed. No remaining import of that package exists under `pkg/scheduler`. The change is small and single-purpose.

## Five-axis assessment

- **Correctness:** Value matches the canonical constant; output of `truncateMessage` is identical for all inputs. No issues.
- **Readability & simplicity:** Removing the local variable `max` (which shadowed the builtin) is a small improvement. No issues.
- **Architecture:** Removes a cross-package dependency from the scheduler, which is the goal. It does add a duplicated constant that must be kept in sync by hand (Finding 1).
- **Security:** No change to input handling; truncation still happens before API validation. No issues.
- **Performance:** Constant replaces a package-var read in a failure path only. No issues.

## Findings

**Consider:** `pkg/scheduler/schedule_one.go:58-61` — the scheduler now holds a hand-copied `1024` that must track `validation.NoteLengthLimit`, and nothing checks that they stay equal.
- *Why it matters:* Before this change the two values could not diverge. If validation lowers the limit (for example to 512), the scheduler keeps writing 1024-byte messages, and validation rejects any event whose message exceeds the new limit (`pkg/apis/core/validation/events.go:183`). The comment documents the assumption that the limit never decreases, but no test enforces it.
- *Suggested fix:* Either accept the trade-off as written, or add a test that asserts `noteLengthLimit == validation.NoteLengthLimit`. That test must live outside `pkg/scheduler`, because the import restriction forbids that package from importing `pkg/apis/core/validation`.
- *Regression status:* Introduced by this change.

**Consider (pre-existing):** `pkg/scheduler/schedule_one.go:852-857` — `truncateMessage` has no test for its length boundary or its truncation output. Inverting the condition at line 853 (`<=` to `<`) leaves the focused test suite green.
- *Missing test cases:* (a) a message of exactly 1024 bytes is returned unchanged; (b) a 1025-byte message is returned as exactly 1024 bytes ending in `" ..."`. No long-message fixture exists in `pkg/scheduler` tests (no `strings.Repeat` and no 1024-length literal were found). The existing calls at `schedule_one_test.go:2098` and `:5062` only exercise the function through error strings.
- *Suggested fix:* Add a table-driven test for `truncateMessage` at lengths 1023, 1024 and 1025 that checks the output length and suffix.
- *Regression status:* Pre-existing. The truncation logic and its lack of boundary tests predate this change. The PR only changes where the constant comes from.

## Verification

- **Checkout:** clean; HEAD `d9cf69d74a25a209e79c7061ff86a14ab4b4b634` is the reviewed ref. Checked before and after the runs.
- **Focused tests on `review-head`:** `go test -count=1 -run 'TestSchedulerScheduleOne$|TestHandleSchedulingFailure|TestSchedulerFailedSchedulingReasons' ./pkg/scheduler/` → `ok` (18.2s).
- **`go vet ./pkg/scheduler/`:** no output.
- **Condition inversion (Step 2 experiment):** `<=` changed to `<` at `schedule_one.go:853`, applied through a `-overlay` file in the work directory; the clone was not modified. The same focused tests passed, so the mutant survived. A sanity run with a compile-breaking overlay reported `undefined: undefinedSentinel`, which confirms the overlay was applied. See Finding 2.
- **Not run:** the full `pkg/scheduler` suite, the repository's import-restriction verification script, and integration tests. The packet contains no test changes and no verification story from the author.

## Pre-existing vs. regression

- Finding 1 is a regression introduced by this change (a duplicated constant that can drift).
- Finding 2 is pre-existing (missing boundary test for `truncateMessage`).
- No other defects were found in the diff.

## Merge recommendation

**Approve.** No Critical or Required items. The change removes a cross-package dependency with no behavior change. Finding 1 is optional, and Finding 2 is a pre-existing gap that this PR does not need to fix.
