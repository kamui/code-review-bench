# Review: mui/base-ui#5460 — [field] Sync controlled value changes with field state

**Reviewed ref:** `review-head` = `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`. Checkout clean (`git status --short` empty before and after the review). Merge-base with `main` = `30b8ea2004fa999bed151204208676c6c0a9d261`. Range `main...review-head`: 2 files, +197 / −26.

The packet records this PR as merged. The review treats the head as pending, and any recommendation below applies as a follow-up if the change is already in `main`.

## Context

Per the PR body, `Field.Control` now syncs from the controlled `value` prop through `useValueChanged`, as its sibling controls already do. The intended fixes are: dirty state clearing for non-string controlled values, filled/dirty/validity updating on programmatic changes, `details.cancel()` being honored, and `data-focused` not latching when a focused control is disabled or unmounted.

## Findings (most severe first)

### 1. Required — regression: controlled values are registered in serialized form, which changes form-level values

`packages/react/src/field/control/FieldControl.tsx:93` (`serializedValue` passed to `useRegisterFieldControl`)

The string serialization is only needed for the dirty baseline comparison, but it is applied to the registration. The registration value also feeds `getValueForForm` in `useFieldControlRegistration.ts` and the field values that `useFieldValidation.ts` (around line 255) passes to `validate(value, formValues)`. Verified on this head with a scratch test: a `<Field.Control value={5}>` inside a `<Form>` reaches another field's validator as `formValues.count` equal to the string `'5'`. Before this change the registration carried the raw `5`. Arrays change the same way (now a comma-joined string), and `null` becomes `undefined`. The PR body does not mention this type change.

Fix: keep the raw controlled value in the registration, and serialize only at the dirty comparison (line 111 and the `initialValue` baseline), for example by comparing against `String(validityData.initialValue ?? '')`. Verify against the other dirty helper in `itemEquality.ts`. Add a `Form`-level test that pins the type of `formValues` for a numeric controlled value, next to the existing numeric dirty test.

### 2. Pre-existing — `data-focused` stays latched when a focused control is disabled or unmounted

`packages/react/src/field/control/FieldControl.tsx:158` (`onFocus`/`onBlur` only; there is no reset on disable or unmount)

Verified on this head with jsdom scratch tests: focus a `Field.Control`, then rerender it with `disabled`, and `Field.Root` keeps `data-focused`. The same happens when the control unmounts while the root remains. Both assertions failed. The PR body says this is fixed, but neither changed file contains a focus reset for these paths, so the claim and the diff disagree.

Fix: when `disabled` becomes true, and on unmount, call `setFocused(false)` (an effect keyed on `disabled` with a cleanup). Browser blur behavior was not verified, because no browsers are available here. The jsdom result matches the path the PR body describes.

### 3. Nit: the PR body describes code that is not in the merged diff

The PR body says a `processedValueRef` guards against re-validating on the prop echo. No such ref exists in the diff. The actual guard is the `if (isControlled) { return; }` early return in `onChange` at `FieldControl.tsx:144`. The body's open question also says programmatic changes do not call `clearErrors`, but `FieldControl.tsx:110`, inside the `useValueChanged` callback, does call `clearErrors(name)` on this head.

Fix: correct the PR description, or the code comments, so the record matches the merged behavior.

### 4. Optional: the programmatic `clearErrors` path has no test

`packages/react/src/field/control/FieldControl.test.tsx:142` ("syncs state and validates when the controlled value changes programmatically")

`FieldControl.tsx:110` clears existing errors on any programmatic controlled change. The test at line 142 asserts filled, dirty, and validate calls, but not error clearing. That behavior is the one the PR body's open question is about.

Fix: add an assertion that a programmatic change clears an existing error, for example with a server error set through a `Form`. This pins the behavior that was decided.

### 5. Optional: `details.cancel()` only partly stops the internal handling

`packages/react/src/field/control/FieldControl.tsx:149`

`setDirty` and `setFilled` run at lines 149–150, before the `!details.isCanceled` check at line 153. A canceled uncontrolled change therefore still updates dirty and filled, and only validation and `clearErrors` are skipped. The PR body says cancel "stops the internal handling". The existing `defaultPrevented` check has the same ordering, so the author may intend this. Either move the cancel check earlier or narrow the description.

### 6. FYI: an existing test was rewritten

`packages/react/src/field/control/FieldControl.test.tsx:19` ("avoids rerendering for uncontrolled input changes")

The test used to count renders of a wrapper component. It now counts render-prop calls on `Field.Control`, which measures the control's own renders and is the more meaningful check. Confirm that the change of measurement was intended.

## Verification

- `packages/react/src/field/control/FieldControl.test.tsx`: 26 passed, 1 skipped (`it.skipIf(isJSDOM)`, the SSR autofocus test).
- `packages/react/src/form`, `packages/react/src/field`, and `packages/react/src/internals/useValueChanged`: 12 files, 290 passed, 9 skipped.
- Scratch tests were run from the work directory, and the clone was not modified. The two focus-latch cases failed, which confirms finding 2. The form-value type check returned `'5'` instead of `5`, which confirms finding 1.
- Not run: the condition-inversion mutation experiment. The task permits scratch tests but does not explicitly permit a mutated disposable copy, so the mutation step was not performed. For the same reason, I cannot name a test that a mutation leaves green. The nearest evidence is finding 4.
- Not run: browser or chromium tests. Browser blur behavior for finding 2 is therefore unverified.
- No review subagents were used. The review was done inline, since the change is two files and about 200 lines.

## Merge recommendation

**Request changes.** Finding 1 is a regression that must be fixed. Findings 2 and 3 are needed so the PR record matches the code. The packet shows the PR as already merged, so treat these as follow-up items.
