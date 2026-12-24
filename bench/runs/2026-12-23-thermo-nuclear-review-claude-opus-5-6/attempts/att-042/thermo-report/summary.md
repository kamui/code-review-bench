# Thermo-nuclear review: mui/base-ui#5460, "[field] Sync controlled value changes with field state"

Range reviewed: `30b8ea200..14d39e5d1` (`main...review-head`), 2 files.

The change moves all field bookkeeping for controlled inputs (dirty, filled, clearing server errors, validation) out of the DOM `onChange` handler and into a `useValueChanged` layout effect keyed on the serialized `value` prop. The common case, a string state that starts as `''`, works, and the numeric dirty bug is fixed. But the DOM path now does nothing for controlled inputs, and the prop path does not cover every case the DOM path used to. That causes the regressions below. The first two should be fixed before release.

How it was checked: the existing field, fieldset, form and input suites pass on the head in jsdom (303 passed, 9 skipped). I also ran scratch probes against both the merge-base and the head sources. Every "before / after" statement below was observed in those runs. Nothing was checked in a real browser.

## Findings

### 1. [High] Controlled inputs whose value is ever `undefined` or `null` stop updating field state, and can leave a form unsubmittable

Location: `packages/react/src/field/control/FieldControl.tsx`, lines 105-108 and 142-146 (with `value`/`serializedValue` at 83-86).

The `onChange` handler returns early whenever `valueProp !== undefined`, relying on the `useValueChanged` effect to do the work. That effect returns early whenever `serializedValue === undefined`. Two ordinary situations fall through both paths:

- **The value starts as `undefined`** (for example `useState<string>()`, or a React Hook Form `Controller` with no default value). `useControlled` fixes its mode on the first render, so `valueUnwrapped` stays `undefined` for the life of the component. After the first keystroke `valueProp` is a string, so `onChange` returns early, while `serializedValue` never changes, so the effect never fires. Typing `a`, `ab`, `abcd`, then clearing called `validate` 4 times before the change and once after it; dirty, filled and the error stayed frozen at the first keystroke.
- **The consumer maps an empty input to `null` or `undefined`** (`onValueChange={(v) => setValue(v === '' ? null : v)}`). Clearing a `required` field in `onChange` mode used to show the required error and remove `data-filled`. Now the field keeps `data-filled`, is not marked dirty, and does not validate, although the DOM input is empty.

The first case can block submission permanently. With `<Form validationMode="onBlur">`, a `validate` that requires 3 characters, and an initially `undefined` value: type `a`, blur, then correct it to `abcd` and blur. Before the change the error cleared and the form submitted. After it, the custom validity message set by the first blur is never cleared, because only the change path clears it; `commit` then sees the old `validationMessage` and skips the custom validator. The error stays and `onFormSubmit` is never called, however often the user submits.

React and Base UI log development warnings for these patterns, but they worked in the field before this change. The early return in `onChange` should apply only when the prop path will actually handle the edit, and a transition to `null`/`undefined` should sync as an empty value.

### 2. [High] Normalizing a controlled value on blur erases the blur validation result

Location: `packages/react/src/field/control/FieldControl.tsx`, lines 105-115 (interacting with `onBlur` at 161-168).

Trimming or formatting in `onBlur` is common: `<Field.Control value={v} onValueChange={setV} onBlur={() => setV(v.trim())} />`. With `validationMode="onBlur"`, the internal blur handler commits validation for the current DOM value, and the consumer's state update then changes the `value` prop. The new effect responds by calling `validation.change(serializedValue)`. Outside `onChange` mode that becomes `commit(value, true)`, whose revalidation branch in `useFieldValidation.ts` publishes an all-valid state whenever the field is currently invalid and not `valueMissing`, without running `validate`.

Observed results, before and after the change:

- Synchronous `validate` requiring 5 characters, input `"ab "`, trimmed on blur: before, `data-invalid` with "too short"; after, `data-valid` with no error. `validate` ran only for the untrimmed value.
- Async `validate` that rejects: before, the error appeared; after, no verdict is ever published. The `commit` call increments the commit id, which discards the pending result, and then returns without starting a new validation.
- Native `pattern` mismatch with uppercasing on blur: before, invalid; after, `data-valid`.

The user therefore leaves an invalid field and sees it marked valid. The error appears only when normalization happens to be a no-op. `NumberFieldInput` already guards against exactly this with `blockRevalidationRef` (`packages/react/src/number-field/input/NumberFieldInput.tsx`, lines 101-110 and 215). `Field.Control` adopted the same sync without an equivalent guard, and none of the new tests cover blur.

### 3. [Medium] Clearing a controlled input after a successful submit now shows a validation error

Location: `packages/react/src/field/control/FieldControl.tsx`, lines 105-115.

Take a default-mode form with a `required` controlled input and `onFormSubmit={(values) => { save(values); setValue(''); }}`. Before the change, the form submitted and the emptied field showed no error. After it, the field immediately gets `aria-invalid="true"`, `data-invalid` and the required message, straight after a successful submission.

The programmatic reset goes through `validation.change('')`. `shouldValidateOnChange()` is true because `submitAttemptedRef` is never reset, and the required error is not suppressed because `markedDirtyRef` was set by the submit and `setDirty(false)` does not reset it. The field ends up not dirty but invalid. The same thing happens in `onChange` mode with a reset button, or with an input that adds an item on Enter and then clears itself: a validator that rejects empty values now reports an error on the freshly reset field.

The PR intends programmatic changes to validate, and other controls such as Select behave this way. But the PR describes form resets as a case where an old error should go away, and here a reset creates a new one. Clear-after-submit is far more common for text inputs than for the sibling controls. Returning to the initial value programmatically should clear validity rather than run a full validation, or this behavior change needs to be called out.

### 4. [Low] `data-filled` stays set when a control is replaced by, or remounted as, an empty controlled input

Location: `packages/react/src/field/control/FieldControl.tsx`, lines 99-103.

The old effect called `setFilled(false)` on mount when the controlled value was `''`. The new mount effect only ever sets filled to `true`, and `useValueChanged` does not fire on mount. `filled` lives in `Field.Root`, so it outlives the control. Two cases regressed, both observed: changing the `key` of a `Field.Control` so that an instance with `value="abc"` is replaced by one with `value=""`, and hiding a control, clearing its value while it is hidden, then showing it again. In both, `Field.Root` lost `data-filled` before the change and keeps it after. Styles that depend on it, such as floating labels, then render as if the empty input had text. The mount effect should also set `false` for an empty controlled value.

### 5. [Low] `Combobox.Input render={<Input />}` now feeds label text into the field's validation and dirty state

Location: `packages/react/src/field/control/FieldControl.tsx`, lines 105-115.

The combobox test suite covers rendering a field-aware `Input` as the combobox input. In that composition the inner `Field.Control` receives the combobox's display text as its controlled `value`. Previously only typing reached the field through it. Now every programmatic text update does too, although the field's real value is the selected item.

- In `onChange` mode, selecting "Banana" from object items used to call `validate` once, with the item. It now calls it twice, first with the string `"Banana"` and then with the item. In `multiple` mode, selecting an item after typing adds a `validate('')` call before the array.
- When only the label changes, no later call corrects the result. With `value="b1"` and items that load after mount, the text changes from empty to "Banana" and an untouched field becomes `data-dirty` and is validated against `"Banana"`. With a validator that expects an item object, relabeling the items turned an untouched, valid selection into `data-invalid`. Before the change both cases left the field pristine and made no `validate` calls.

`Field.Control` should skip this sync when another control owns the field registration.

### 6. [Low] Controlled inputs ignore `details.cancel()` and the existing `defaultPrevented` guard

Location: `packages/react/src/field/control/FieldControl.tsx`, lines 142-157.

The `defaultPrevented || isCanceled` check sits after the early return for controlled inputs, so it only applies to uncontrolled ones. When a consumer updates its state and also calls `details.cancel()`, or when the native event was default-prevented, the prop change still clears the server error and validates. For the prevented case this is a regression: the same controlled input made 0 `validate` calls before the change and 1 after. For `cancel()`, the PR description says it "now stops the internal handling", but a controlled input that updates its value still validates. The existing "change is prevented" test and the new cancel test both use uncontrolled inputs, so neither catches this.

### 7. [Low] `validate` receives a different type on submit for non-string controlled values

Location: `packages/react/src/field/control/FieldControl.tsx`, lines 85-97.

The serialized value is registered as the field's value, not just used for the dirty comparison. `useFieldControlRegistration` passes the registered value to `validate` on form submit and on `actionsRef.validate()`. With `value={5}`, submit used to call `validate(5)` and now calls `validate("5")`. With a `<select multiple>` rendered through `Field.Control` and `value={['a']}`, it used to pass `['a']` and now passes `"a"`, or `"a,b"` for two selections. A submit-time validator such as `(v) => (v.length >= 2 ? null : 'Pick two')` then counts characters instead of selections and silently gives the wrong answer. Change and blur validation already passed strings, so consistent strings are defensible for scalar values, but the PR presents this only as a dirty-baseline fix. Joining arrays with commas matches neither the prop nor the DOM value. Either keep the raw value for validation and serialize only for the comparison, or document the change.

## Question

The PR description does not match the committed code. It describes a `processedValueRef` guard that does not exist in the diff. It says a control that unmounts or becomes disabled while focused no longer keeps `data-focused`, but there is no such code, and in my probe `data-focused` stayed set in both cases, as it did before the change. It also says the PR does not call `clearErrors(name)` on programmatic changes, but line 110 does. Was a different revision meant to be pushed, or is the description out of date?

## Other areas checked

- **Security:** no new input handling, HTML injection, secrets or network access.
- **Developer workflow and feature gates:** no changes to scripts, environment variables, dependencies or gated features.
- **Effect ordering:** the registration effect runs before the sync effect, so the baseline and form values are current when validation runs. If a parent sets new `Form` errors in the same render as a value change, the new errors still win.
- **Programmatic changes while disabled:** these now run `validate`, and the result shows once the field is enabled again. This matches how the sibling controls are written, so it is not reported as a finding.
