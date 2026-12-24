# Thermo-nuclear review: mui/base-ui#5460

Range reviewed: `30b8ea200..14d39e5d1` (`FieldControl.tsx` and its test).

The numeric dirty-state fix works, and a controlled value set from code now reaches field state. The problem is how it gets there. `Field.Control` used to react only to DOM change events. It now ignores those events when controlled and treats every change of the `value` prop as if the user had typed it. Several common controlled-input flows that worked at the merge-base break as a result.

I found eight actionable issues: one high, four medium and three low. I reproduced each one with a scratch jsdom test run against both the merge-base source and the head source. Every regression below passes on the merge-base and fails on the head. The existing Field, Form, Input, Combobox, Autocomplete and Number Field jsdom suites still pass on the head (1747 passed, 81 skipped), so none of these cases is covered. Chromium-only behavior was not tested.

I found no security, developer-experience or feature-gate issues in the diff.

## Findings

### 1. Normalizing the value on blur erases the `onBlur` validation error

**Priority: High.** `packages/react/src/field/control/FieldControl.tsx`, lines 105-115.

With `validationMode="onBlur"`, a controlled input that trims or formats its value in `onBlur` no longer shows its validation error. The internal `onBlur` handler calls `validation.commit(...)`, which publishes the error. The consumer's `setValue(value.trim())` then changes the prop, so the new `useValueChanged` callback calls `validation.change(serializedValue)`. Outside on-change validation, that runs `commit(value, true)` (`useFieldValidation.ts`, `change`). This revalidation pass does not run `validate`. If the field is invalid and not `valueMissing`, it calls `publishAllValid`, which wipes the error just published. If `validate` is async, the same call increments `validationCommitIdRef`, so the pending result is discarded and nothing replaces it. I typed `"bob "`, blurred with a trim handler, and used a validator that always returns `'taken'`. The merge-base shows `taken` for both the sync and async validators; the head shows no error for either. The user leaves the field with an invalid value and sees no error until submit. `NumberFieldInput.tsx` (lines 101-110) already guards against this with `blockRevalidationRef`; `Field.Control` needs an equivalent.

### 2. Clearing a required input after a successful submit immediately shows a required error

**Priority: Medium.** `packages/react/src/field/control/FieldControl.tsx`, lines 105-115.

A form that submits successfully and then resets its controlled input with `setValue('')` now ends up invalid. `Form` sets `submitAttemptedRef.current = true` on submit and never resets it, so `shouldValidateOnChange()` returns true from then on, even in the default `onSubmit` mode. The reset changes the `value` prop, the new callback calls `validation.change('')`, and that runs a full `commit('')`. `markedDirtyRef` is already true from typing, so the `valueMissing` suppression in `getState` does not apply. I typed `hello` into a `required` control, submitted, and cleared the value in `onFormSubmit`. The submit handler ran once on both versions, but only the head then has `data-invalid` on the field. Comment boxes, chat inputs and "add another" forms all follow this pattern, so users see an error straight after a successful submission. The PR description names resets as a case it wants to improve, so this outcome is probably not intended.

### 3. A field-aware `Input` inside Combobox or Number Field validates display text and can mark a valid value invalid

**Priority: Medium.** `packages/react/src/field/control/FieldControl.tsx`, lines 105-115.

`<Combobox.Input render={<Input />} />` is covered by existing tests (`ComboboxRoot.test.tsx`, lines 9089, 9133 and 9177). In that composition the inner `Field.Control` receives the display text as its controlled `value`, while the root validates the real value. Programmatic text updates were previously ignored by the inner control. Now each one calls the field's validator with the text. When the text updates after the root has validated, the text result wins. I used object items, `validationMode="onChange"`, and a validator that accepts only objects, then set the Combobox value from code. The merge-base calls the validator once with `{ value: 'fr', label: 'France' }` and the field is valid. The head calls it again with `"France"` and the field becomes `data-invalid`. Number Field fails the same way: after typing `2000` and blurring, formatting to `2,000` triggers an extra validator call with the string `"2,000"`, and a validator that requires a number marks the field invalid. The inner control should not sync field state when a composite root owns the value.

### 4. Clearing a controlled input to `null` or `undefined` leaves the field state stale

**Priority: Medium.** `packages/react/src/field/control/FieldControl.tsx`, lines 106-108 and 142-146.

When the user empties a controlled input and the consumer stores the empty value as `null` or `undefined`, neither path updates the field. The change handler returns early because the control was controlled when the event fired. The prop callback then returns early because `serializedValue` is `undefined`. I used a required `type="number"` control starting at `5`, with `onValueChange={(v) => setValue(v === '' ? null : Number(v))}` and `validationMode="onChange"`, and cleared it. The input is empty on both versions. The merge-base reports not filled, dirty and invalid. The head still reports filled, not dirty and not invalid, so the required error never appears. The result is the same with `undefined`. React warns about both values, but this is a common way to represent an empty number, and field state tracked it correctly before this change.

### 5. Submit validators now receive a string instead of the controlled value

**Priority: Medium.** `packages/react/src/field/control/FieldControl.tsx`, lines 85-97.

Registering `serializedValue` fixes the dirty baseline, but the registered value is also what validation uses. On form submit and on `actionsRef.validate()`, `useFieldControlRegistration` calls `commit(getRegistrationValue(registration))`, which passes `registration.value` to the consumer's `validate`. With `value={5}`, the submit validator received the number `5` at the merge-base and receives `"5"` on the head. A validator such as `(v) => typeof v === 'number' ? null : 'must be number'`, or a `z.number()` schema check, passed on submit before and now always fails. In my test `onFormSubmit` ran once on the merge-base and never on the head, so the form can no longer be submitted. Array values are likewise passed as a comma-joined string. The PR description presents serialization only as a dirty-comparison fix and does not mention this change. Serialize only for the baseline and comparison, or call out the validator change as breaking.

### 6. Remounting the control with an empty value leaves `data-filled` set

**Priority: Low.** `packages/react/src/field/control/FieldControl.tsx`, lines 99-103.

The removed layout effect called `setFilled(false)` on mount when the controlled value was `''`. The replacement only ever sets `true`, and `useValueChanged` does not fire on mount. `filled` lives in `Field.Root`, so it survives a remount of the control. I reset a field holding `abc` by calling `setValue('')` and changing the `key` on `Field.Control` together. The merge-base clears `data-filled`; the head keeps it on an empty input. The same applies when a conditionally rendered control is cleared while unmounted. Styles keyed on `data-filled`, such as floating labels, then render in the wrong state.

### 7. Prevented and canceled changes still validate and clear errors when the control is controlled

**Priority: Low.** `packages/react/src/field/control/FieldControl.tsx`, lines 110-114 and 142-156.

The `defaultPrevented` and `details.isCanceled` checks now sit after the `isControlled` early return, so only uncontrolled inputs reach them. If the consumer still stores the value, the prop callback always calls `clearErrors(name)` and `validation.change(...)`. I ran the existing "does not clear errors or validate when change is prevented" scenario with a controlled value. The merge-base keeps the server error and does not validate; the head clears the error and validates. `details.cancel()` has the same gap: a controlled handler that sets the value and cancels still triggers validation, which contradicts the description's claim that cancel "now stops the internal handling". For uncontrolled inputs, a canceled change also still updates dirty and filled, because lines 149-150 run before the check. The new test covers only validation on an uncontrolled control.

### 8. Checkbox and radio inputs with a static `value` no longer validate on change

**Priority: Low.** `packages/react/src/field/control/FieldControl.tsx`, lines 142-146.

For `type="checkbox"` and `type="radio"`, `value` is the submitted token and does not change when the input is toggled. The new code treats any defined `value` as controlled and returns from the change handler, and the prop callback never fires because the prop stays the same. With `<Field.Control type="checkbox" value="yes" />` and `validationMode="onChange"`, clicking the input calls `validate` once on the merge-base and never on the head. The early return also skips `clearErrors`, so a server error on such a field stays after the user changes it. Base UI has dedicated Checkbox and Radio components, which limits the exposure, but `Field.Control` accepts these native types.

## Questions

**Is the pull-request description out of date, or is part of the change missing?** The description and the head commit disagree in three places. It describes a `processedValueRef` guard that does not exist in the code. It says the PR does not call `clearErrors(name)` on programmatic changes, but line 110 does. It also says a control that unmounts or becomes disabled while focused no longer latches `data-focused`, but the diff contains no such fix: in my tests `data-focused` stays set in both cases, exactly as on the merge-base. If the focus fix was meant to ship, it still needs to be added.
