# Code review: mui/base-ui#5460, "[field] Sync controlled value changes with field state"

**Reviewed ref:** `14d39e5d1ad6b7aca2fb067415dba09c6bea219b` (`review-head`), committed range `main...review-head`, 2 files, +197 / −26. The checkout was clean (`git status --short` empty) and `HEAD` matched the PR head before and after the review.

**Context:** The PR body says `Field.Control` ignored controlled value changes, so dirty and filled state and validity went stale, and dirty never cleared for non-string values. It claims three further fixes: a `processedValueRef` guard, cancel support in `onValueChange`, and a focus-latch fix. Those are checked against the diff below.

**Verification run (jsdom, from the clone):**
- `src/field` and `src/internals/useValueChanged`: 11 files, 242 passed, 9 skipped, 0 failed.
- `src/form`, `src/input`, `src/number-field`: 590 passed, 19 skipped, 0 failed.
- Mutation experiment: **not performed.** The task does not explicitly permit testing a disposable copy, so "the suite would not catch X" below is reasoned from reading the tests, not shown by running a mutant.

## Findings (most severe first)

**1. Required: no test covers the new `clearErrors` on programmatic change.** `FieldControl.tsx:110` calls `clearErrors(name)` inside the `useValueChanged` callback, so a value set from code now clears a Form server error. No test asserts this. The programmatic-sync test (`FieldControl.test.tsx:142`) checks filled, dirty and validate calls only, and the only Form-error test (around line 208) covers the prevented-DOM-change case. Removing line 110 would leave the suite green. Add a test that renders a controlled field inside `<Form errors={...}>`, changes the value from code, and asserts the error is cleared.

**2. Consider: `details.cancel()` is honored only on the uncontrolled path.** The controlled branch returns at `FieldControl.tsx:144–146`, before the `isCanceled` check at `:153`. If a controlled consumer calls `details.cancel()` and still calls `setValue(value)`, the new value reaches `useValueChanged` (`:105`), and dirty, filled, clearErrors and validation all run. Cancel therefore works only when the consumer leaves the value unchanged. The PR body says cancel "now stops the internal handling," which is true only for uncontrolled fields. This is pre-existing: cancel was ignored in both paths before. Either document that the `value` prop is the only source of truth for controlled fields, or make cancel behave the same way in both paths, and add a test for the chosen behavior.

**3. Consider: controlled keystrokes that change validity now commit twice (regression candidate, not measured).** Before, dirty, filled, clearErrors and validation ran inside the change event, so they batched with the parent's `setValue` into one render. Now they run in a layout effect (`FieldControl.tsx:105–115`) after the parent's render. A state change there triggers a second synchronous commit. Expect an extra commit per keystroke when validation changes state, for example `validationMode="onChange"` with a synchronous `validate`. The render-count test (`:47`) covers only the no-validation case, where the setState calls bail out, so it does not detect this.

**4. FYI: the PR body describes a `processedValueRef` guard that is not in the diff.** The code uses `if (isControlled) return;` at `FieldControl.tsx:144` instead. Behavior is still one validation per keystroke (covered by the test at `:97`), but the description of the mechanism is wrong.

**5. FYI: the PR body claims a focus-latch fix that is not in the diff.** The body says a control that unmounts or becomes disabled while focused no longer latches `data-focused`. Neither changed file has such a change (only the `autoFocus` effect moved, `FieldControl.tsx:119–123`), and no test covers it. The claimed fix is absent from `main...review-head`: either add it or remove the claim.

**6. FYI: the PR body's open question is stale.** It says the PR does not call `clearErrors(name)` on programmatic change. The code does (`FieldControl.tsx:110`), so the question as written is already answered by the diff. Update the body, or drop the question if the behavior is intended.

**7. Nit: an existing test was rewritten to measure a different component.** `avoids rerendering for uncontrolled input changes` (`FieldControl.test.tsx:19`) used to count renders of a wrapper component, which cannot re-render on a keystroke. It now counts renders of the `Field.Control` render prop. The assertions are unchanged (`toBe(afterFirstChange)`, `<= initial + 1`), so the check is now about the control itself. That is a reasonable change, but the PR body does not mention it.

## Five-axis pass (summary)

- **Correctness:** The numeric and array dirty bug is fixed (`serializedValue` at `FieldControl.tsx:86`, covered by the numeric dirty test at `FieldControl.test.tsx:116`). Programmatic sync updates filled, dirty and validity. The items in findings 1, 2 and 5 are the gaps.
- **Readability:** Acceptable. The `isCanceled` and `isControlled` branches are clear, and the comment at `:85` explains the serialization.
- **Architecture:** Reuses `useValueChanged`, as the sibling controls do. No new abstraction.
- **Security:** No concern in the changed code.
- **Performance:** Finding 3.

## Merge recommendation

**Approve.** The change fixes two real, pre-existing bugs: dirty state for non-string values, and field state going stale after programmatic changes. The existing field, form and number-field suites pass, and I found no Critical issues. Before treating the work as complete, add the test in finding 1 and correct the PR body (findings 4–6). Findings 2 and 3 are follow-ups about design and performance. This applies to the committed change as reviewed; the packet records the PR as already merged.
