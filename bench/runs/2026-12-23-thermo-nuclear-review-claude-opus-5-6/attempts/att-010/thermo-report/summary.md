# Thermo-nuclear review: mui/base-ui#5460

This change makes `Field.Control` sync field state from its controlled `value`. That fixes the stale and dirty-state bugs it targets, but it introduces five regressions: three medium and two low priority. The most important are that normalizing on blur erases the validation error, and that clearing an input after a successful submit shows a new one.

Each finding was reproduced in jsdom with the same scratch test on the merge-base (`30b8ea200`) and the head (`14d39e5d1`). The existing field, form, input and fieldset tests pass on the head (303 passed, 9 skipped). Browser behavior was not tested.

## Findings

### 1. Normalizing a controlled value on blur erases the blur validation error

**Priority: Medium.** `packages/react/src/field/control/FieldControl.tsx:105-115`

The new `useValueChanged` callback calls `validation.change()` for every controlled value change, including one the consumer makes in the same blur or Enter event that has just validated the field. A common case is `validationMode="onBlur"` with `onBlur={() => setValue((v) => v.trim())}`.

Trace: the internal `onBlur` handler calls `validation.commit()` with the untrimmed DOM value and publishes the error. The trimmed value arrives in the same render, so the new layout effect calls `validation.change('ab')`. In `onBlur` mode that becomes `commit(value, true)`. The field is now `valid === false` and not `valueMissing`, so `useFieldValidation.ts` takes the `publishAllValid` branch without calling `validate`. With an async validator, the same call increments `validationCommitIdRef`, so the pending result is discarded and nothing replaces it.

I ran this on both revisions with a "too short" validator, typing `"ab "` and blurring. The base shows `data-invalid` and "too short". The head shows `data-valid` and no error for the sync validator, and neither validity attribute nor an error for the async one. `validate` ran once, with `"ab "`, in each case. The user leaves an invalid field that looks valid and only sees the problem on submit.

`NumberFieldInput.tsx:104-107` already guards against this with `blockRevalidationRef`, but only for its own normalization. `Field.Control` needs an equivalent that covers a value change caused by the consumer during the event that committed validation.

### 2. Clearing a controlled input after a successful submit immediately shows a validation error

**Priority: Medium.** `packages/react/src/field/control/FieldControl.tsx:105-115`

Submitting a form and then resetting its controlled input, for example `onFormSubmit={(data) => { save(data); setName(''); }}`, now marks the emptied field invalid straight after the successful submit. This happens in the default `onSubmit` validation mode.

Trace: `Form` sets `submitAttemptedRef.current = true` on the first submit and never resets it, and the field's submit-time `validate` sets `markedDirtyRef.current = true`. The reset to `''` now reaches `validation.change('')`. `shouldValidateOnChange()` returns true because a submit was attempted, so a full `commit('')` runs. `markedDirtyRef` is still true, so `valueMissing` is not suppressed either.

I ran this on both revisions by typing "Bob", submitting, and resetting in `onFormSubmit`. Both save `{ n: 'Bob' }` once. The base ends with an empty field, `data-valid` and no error. The head ends with `data-invalid`, `aria-invalid="true"` and a visible message, both with `required` and with a custom non-empty validator. Existing add-another, comment and chat forms that clear their input this way will show an error after every successful submission.

The PR intends resets to update validity so that old errors disappear, but here a reset creates an error the user did not cause. The sibling controls share this path, but it is new for `Field.Control` and `Input`, where clearing after submit is routine. A return to the initial value needs to clear validity without running a new validation pass.

### 3. A control that mounts with an empty controlled value leaves the field marked as filled

**Priority: Medium.** `packages/react/src/field/control/FieldControl.tsx:99-103`

The replaced mount effect called `setFilled(false)` when the controlled value was `''`. The new one only ever calls `setFilled(true)`, and `useValueChanged` does not fire on mount. `filled` lives in `Field.Root`, so it survives when the control unmounts or is swapped, and an empty replacement no longer clears it.

I ran two cases on both revisions. In the first, a control holding `'foo'` is hidden and its value is cleared to `''`, then it is shown again. In the second, a keyed control with `'foo'` is swapped for one with `''` inside the same `Field.Root`. The base has no `data-filled` in either case. The head keeps `data-filled` on the root while the DOM input is empty. Styles that depend on it, such as floating labels, stay in the filled position over an empty input until the value next changes.

The added test, "does not set filled state on mount for an empty controlled value", passes only because it starts from a fresh `Field.Root` where `filled` is already false. The mount effect should still clear the state for an empty controlled value.

### 4. Submit-time validators now receive a string instead of the controlled value

**Priority: Low.** `packages/react/src/field/control/FieldControl.tsx:86-97`

Registering `serializedValue` fixes the dirty baseline, but the registered value is also what `useFieldControlRegistration.ts` passes to `commit()`, and so to the public `validate` callback, on submit and on `actionsRef.validate()`. For `value={5}`, the callback used to receive the number `5` there and now receives `"5"`.

I ran `<Field.Control type="number" value={5} />` with `validate={(v) => Number.isInteger(v) ? null : 'int'}` and submitted without editing. The base passes `5` and calls `onFormSubmit`. The head passes `"5"`, shows the error and never calls `onFormSubmit`. A strict check in the other direction, such as `v === 0 ? 'Required' : null`, would stop rejecting the value on submit.

Change and blur validation already passed strings, so a consistent string may be the better contract. However, `validate` types its argument as `unknown`, so TypeScript will not flag affected validators, and the PR describes this only as a dirty-state fix. Either serialize only for the baseline and comparison, or call out the behavior change in the release notes.

### 5. Checkbox-type controls with a `value` no longer update validity when toggled

**Priority: Low.** `packages/react/src/field/control/FieldControl.tsx:142-146`

The early return treats any defined `value` as proof that a user change will come back through the `value` prop. That does not hold for `<Field.Control type="checkbox" value="yes" />`, where `value` is the constant submission value and the user changes `checked`. The change handler returns early and `useValueChanged` never fires, so `clearErrors` and `validation.change` are both skipped.

I ran a `required` checkbox of this form, submitted it unchecked, then checked it. The base clears the error and shows `data-valid`. The head keeps `data-invalid` and "Constraints not satisfied" while the box is checked, until another validation such as a resubmit runs. A server error keyed to the field also stays, because `clearErrors` is not reached. The impact is limited because Base UI has a dedicated `Checkbox`, but `Field.Control` accepts native input types and this worked before. The early return should not apply to checkbox and radio inputs.

## Question

### Is the pull request description out of date?

The description does not match the head commit in three places. It says a control that becomes disabled while focused no longer latches `data-focused`, but the diff has no such change, and in my probe the head still kept `data-focused`, as the base does. It describes a `processedValueRef` guard that is not in the code. It also says the PR does not call `clearErrors(name)` on programmatic changes, but `FieldControl.tsx:110` does. Was the focus fix dropped on purpose? If so, the description should be updated before it feeds the release notes.

## Other areas checked

I found no security issue, feature-gate leak or change to the local development workflow. The diff touches one component and its tests, and adds no dependencies, scripts or configuration.
