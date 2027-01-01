# Code review: mui/base-ui#5460 "[field] Sync controlled value changes with field state"

**Reviewed ref:** `review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`, the PR head. The clone was clean (`git status --short` empty) before and after the review. Range: `main...review-head` (merge-base `30b8ea2004fa999bed151204208676c6c0a9d261`), 2 files, +197 / −26.

**Verdict: Approve.** The core fix is sound and the change follows the sibling controls' pattern. The PR is already merged, so the items below are follow-ups. No Critical or Required items were found.

## Findings

**Consider:** A canceled uncontrolled change still updates dirty and filled state, while validation is skipped.

`onChange` calls `setDirty` and `setFilled` (`FieldControl.tsx:149-150`) before the `isCanceled` check (`FieldControl.tsx:153`). Other controls return before any state update when a change is canceled (for example `SwitchRoot.tsx:195`). After `details.cancel()`, `data-dirty` and `data-filled` reflect the new text, but `clearErrors` and `validation.change` do not run. The resulting validity still describes the previous value. The PR body says cancel now "stops the internal handling", and this path stops only part of it. Move the `isCanceled` check above the dirty and filled updates, or state in the PR why dirty and filled should follow the DOM.

**Consider:** Filling a controlled value after mount now marks the field dirty.

The baseline is captured once, at first registration (`useFieldControlRegistration.ts:91-101`). A control that mounts with `value={null}` captures `''` from the DOM. If the value is later loaded programmatically, for example to 'John', `setDirty(serializedValue !== initialValue)` at `FieldControl.tsx:111` sets `data-dirty`. Before this change, programmatic changes never touched dirty state. Sibling controls behave the same way (`SwitchRoot.tsx:107`), so this is probably intended. Edit forms that hydrate after mount will now show dirty on load, so confirm that this is intended and cover it with a test or document it.

**Consider:** The controlled sync effect repeats the uncontrolled `onChange` sequence.

The `useValueChanged` callback (`FieldControl.tsx:110-114`) runs `clearErrors`, `setDirty` with the `?? ''` baseline, `setFilled`, and `validation.change`. The uncontrolled `onChange` runs the same steps at `FieldControl.tsx:148-155`. The two copies can drift, and drift is what this PR fixes. Extract one helper, such as `syncValueState(nextValue)`, and call it from both paths. Keep the uncontrolled path's cancel and `defaultPrevented` guard at its call site.

**Nit:** The `autoFocus` layout effect and `const inputRef` moved below the new sync code with no behavior change (`FieldControl.tsx:117-123`). Put them back where they were so the diff shows only the real change.

**Consider:** Tests do not cover several of the new behaviors.

(a) `does not validate when the change is canceled` (`FieldControl.test.tsx:189`) uses an uncontrolled field and checks only that `validate` is not called. It does not check dirty or filled state, which is the gap in the first finding. (b) No test checks that a programmatic controlled change clears a server error through `clearErrors(name)`, which is new behavior in this PR. (c) The PR body says a pending async validator for the old value could publish stale results after a programmatic change. No test covers that. Add one test for each.

**FYI:** The PR body does not match the diff.

(a) It describes a `processedValueRef` guard. That ref does not exist. The controlled path returns early at `FieldControl.tsx:144-146` instead. (b) It says a control that unmounts or becomes disabled while focused no longer latches `data-focused`. The two-file diff makes no change to that path. (c) Its open question says this PR does not call `clearErrors(name)` on programmatic changes. `FieldControl.tsx:110` does. Correct the PR description or the release notes so they match the merged code.

## Five-axis notes

- **Correctness:** The dirty-state fix for non-string values holds. The controlled path validates once per change, and the cancel behavior is the open item above.
- **Readability:** Duplicated sync logic (third finding) and unrelated code movement (nit).
- **Architecture:** Using `useValueChanged` matches `SwitchRoot` and the other controls, which is good. The duplication in the third finding is the structural item.
- **Security:** No concerns found.
- **Performance:** The controlled echo does not add a render per keystroke. `renders once per keystroke` guards this.

Pre-existing versus regression: every code finding above is introduced by this change. No pre-existing defect was identified in the touched code.

## Verification

- Clone check: `HEAD` equals the PR head `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`, and the tree was clean before and after.
- `packages/react/src/field/control/FieldControl.test.tsx`: 26 passed, 1 skipped.
- `packages/react/src/field`, `form`, `switch`, and `checkbox/root` (15 files): 456 passed, 34 skipped, 0 failed.
- **Not done:** the condition-inversion experiment. The task does not explicitly permit testing a disposable copy in the work directory, so this review did not run it. Test strength for the cancel path and the controlled sync path is therefore judged by reading only. Browser-mode and rendered-output checks were also not run, since browsers are unavailable.

## Merge recommendation

**Approve.** The PR is already merged. Address the cancel inconsistency (first finding) and the test gaps (fifth finding) in a follow-up. Confirm the async-hydration dirty behavior (second finding) with the author. Correct the PR description (sixth finding).
