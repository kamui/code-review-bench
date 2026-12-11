# Thermo Nuclear Review — `mui/base-ui#5460`

Audited range: `30b8ea2004fa999bed151204208676c6c0a9d261..14d39e5d1ad6b7aca2fb067415dba09c6bea219b` (`main...review-head`).

## Findings

### Finding 1: `useValueChanged(serializedValue)` in `FieldControl` corrupts validation and field state when `<Input />` is composed inside another field-aware control

- **Priority:** Medium
- **Location:** `packages/react/src/field/control/FieldControl.tsx`, lines 105–115
- **Evidence traced:**
  - `Input` is a direct wrapper around `Field.Control` (`packages/react/src/input/Input.tsx:16`), so any `<Input />` rendered inside a `<Field.Root>` consumes the surrounding `FieldRootContext`.
  - Composing `<Input />` via `render={<Input />}` inside another field-aware control is an explicitly tested pattern in Base UI (e.g., `packages/react/src/combobox/root/ComboboxRoot.test.tsx:9126-9162`, `packages/react/src/autocomplete/root/AutocompleteRoot.test.tsx:1697`).
  - `ComboboxInput` passes a controlled `value: composingValue ?? inputValue` (`packages/react/src/combobox/input/ComboboxInput.tsx:200`) and only isolates `FieldRootContext` with `DEFAULT_FIELD_ROOT_CONTEXT` when `hasPositionerParent` is true (`ComboboxInput.tsx:453-459`), leaving inline `<Combobox.Input render={<Input />} />` connected to the active `<Field.Root>`. Likewise, `NumberFieldInput` (`packages/react/src/number-field/input/NumberFieldInput.tsx:118,468`) passes `value: inputValue` and `OTPFieldInput` (`packages/react/src/otp-field/input/OTPFieldInput.tsx:93,323`) passes `value: slotValue` without isolating `FieldRootContext`.
  - At merge-base, `FieldControl` only ran `clearErrors`, `setDirty`, and `validation.change` in its DOM `onChange` handler, so non-DOM-change updates in those parent controls (option clicks, programmatic `value` updates, increment/decrement buttons) only ran the parent control's own `useValueChanged` with its typed field value.
  - With the new `useValueChanged(serializedValue, ...)` added at `FieldControl.tsx:105-115`, every time the parent control updates the controlled string `value` prop passed to `<Input />`, `FieldControl` also calls `clearErrors(name)`, `setDirty(...)`, `setFilled(...)`, and `validation.change(serializedValue)` on the same `<Field.Root>`.
  - Verified in jsdom against `review-head`:
    1. For `<Field.Root validationMode="onChange" validate={validate}><Combobox.Root items={objectItems} value={value}><Combobox.Input render={<Input />} />...</Combobox.Root></Field.Root>`, programmatically setting `value` to `{ id: 'fr', label: 'France' }` triggers `AriaCombobox`'s `useValueChanged(selectedValue)` (`packages/react/src/combobox/root/AriaCombobox.tsx:1055-1068`), which calls `validation.change({ id: 'fr', label: 'France' })` (returning `'France not allowed'`) and then calls `syncInputToSelectedLabel()` (`setInputValue('France')`). On the next render, `FieldControl`'s `useValueChanged(serializedValue)` runs **after** `AriaCombobox` and calls `validation.change('France')` with the plain label string. `validate` was called with `[{ id: 'fr', label: 'France' }, "France"]`, the `'France not allowed'` error was erased (`null`), `data-invalid` was removed, and the field became `data-valid=""`.
    2. Clicking an option in `<Combobox.Root>` with object items + `<Combobox.Input render={<Input />} />` invokes `validate` twice (`"France"`, then `{ id: 'fr', label: 'France' }`); clicking an option in `<Autocomplete.Root>` with `<Autocomplete.Input render={<Input />} />` invokes `validate` twice (`"alpha"`, `"alpha"`); clicking `<NumberField.Increment>` with `<NumberField.Input render={<Input />} />` invokes `validate` twice (`"1"`, then `1`); programmatically setting `<OTPField.Root value="1234">` with `<OTPField.Input render={<Input />} />` invokes `validate` five times (`"1"`, `"2"`, `"3"`, `"4"`, `"1234"`).
- **Failure / break caused:** Silently overwrites and clears real validation errors (turning an invalid field valid), passes wrong-typed string values to `validate` (breaking validators that expect objects, arrays, or numbers), triggers duplicate `validate` invocations, and with async `validate` increments `validationCommitIdRef.current` (`packages/react/src/field/root/useFieldValidation.ts:118`) to supersede and discard the parent control's in-flight validation.

### Finding 2: Mount `useIsoLayoutEffect` no longer clears `data-filled` for empty controlled values on remount/swap and omits `data-filled` on mount for controlled custom `render` elements without a DOM `.value`

- **Priority:** Medium
- **Location:** `packages/react/src/field/control/FieldControl.tsx`, lines 99–103
- **Evidence traced:**
  - At merge-base (`FieldControl.tsx:75-82`), the mount/sync layout effect ran:
    ```tsx
    const hasExternalValue = valueProp != null;
    if (validation.inputRef.current?.value || (hasExternalValue && valueProp !== '')) {
      setFilled(true);
    } else if (hasExternalValue && valueProp === '') {
      setFilled(false);
    }
    ```
  - This PR replaces it at `FieldControl.tsx:99-103` with:
    ```tsx
    useIsoLayoutEffect(() => {
      if (validation.inputRef.current?.value) {
        setFilled(true);
      }
    }, [validation.inputRef, setFilled]);
    ```
    relying on `useValueChanged(serializedValue, ...)` (lines 105–115) for `setFilled(serializedValue !== '')`.
  - Because `useValueChanged` initializes its internal ref to the initial `serializedValue` (`packages/react/src/internals/useValueChanged.ts:7,11`), it never fires on mount.
  - Verified in jsdom against `review-head`:
    1. **Stuck `data-filled` on control swap or remount:** Mounting `<Field.Control key="a" value="foo" />` sets `filled = true` in `Field.Root`, then swapping to `<Field.Control key="b" value="" />` (or unmounting while filled, clearing state to `""` while unmounted, and remounting under the same `<Field.Root>`) leaves `data-filled=""` stuck on `<Field.Root>` and its parts because `validation.inputRef.current?.value` is `""` (falsy) and `setFilled(false)` is never called. By contrast, merge-base explicitly called `setFilled(false)` for `hasExternalValue && valueProp === ''`, and sibling controls (`SwitchRoot.tsx:99-103`, `OTPFieldRoot.tsx:148-150`, `NumberFieldRoot.tsx:119-121`, `SelectRoot.tsx:210-212`) unconditionally pass the boolean to `setFilled(...)` on mount.
    2. **Missing `data-filled` on mount for custom `render` elements without a `.value` property on the ref:** Mounting `<Field.Control value="initial" render={<CustomInput />} />` where `CustomInput` forwards its ref to a wrapper `<div>` (so `validation.inputRef.current?.value` is `undefined`) leaves `data-filled` unset on mount (`null`), regressing from merge-base (`hasExternalValue && valueProp !== ''`) and disagreeing with subsequent updates in `useValueChanged` (`FieldControl.tsx:112`), which sets `setFilled(serializedValue !== '')` (`data-filled=""`).
- **Failure / break caused:** Causes `data-filled` / `state.filled` to remain falsely latched when a controlled `<Field.Control value="" />` mounts into a `<Field.Root>` that previously held a filled control (a supported control-swap/remount lifecycle in `FieldRoot.test.tsx`), and causes controlled `<Field.Control>` instances with non-input custom `render` elements to lose initial `data-filled` state on mount until their value changes.

### Finding 3: `details.cancel()` in `onValueChange` for uncontrolled `<Field.Control>` still mutates `dirty` (including `markedDirtyRef`) and `filled`

- **Priority:** Low
- **Location:** `packages/react/src/field/control/FieldControl.tsx`, lines 148–156
- **Evidence traced:**
  - In `FieldControl.tsx:137-157`, the PR adds `&& !details.isCanceled` to the `if (!event.nativeEvent.defaultPrevented && !details.isCanceled)` guard on line 153 around `clearErrors(name)` and `validation.change(inputValue)`, while leaving `setDirty(inputValue !== (validityData.initialValue ?? ''))` (line 149) and `setFilled(inputValue !== '')` (line 150) unconditional above it.
  - Inside `FieldRoot.tsx:69-78`, calling `setDirty(true)` permanently latches `markedDirtyRef.current = true`, which `useFieldValidation.ts:225-228` uses to decide whether a `required` control reports `valueMissing` on blur.
  - Verified in jsdom against `review-head`:
    1. On an uncontrolled `<Field.Control onValueChange={(_v, details) => details.cancel()} />`, firing a change to `'a'` skips `validate` and `clearErrors`, but still sets `data-dirty=""` and `data-filled=""` on `<Field.Root>`.
    2. On an uncontrolled `<Field.Root validationMode="onBlur"><Field.Control required onValueChange={(_v, details) => details.cancel()} /></Field.Root>`, firing canceled changes (`'a'` then `''`) followed by `blur` triggers `data-invalid=""` and renders the `valueMissing` error (`Required`), because `markedDirtyRef.current` was latched to `true` despite `details.cancel()`.
- **Failure / break caused:** Calling `details.cancel()` in `onValueChange` on an uncontrolled `<Field.Control>` only partially stops Base UI's internal handling—`dirty`, `filled`, and `markedDirtyRef` are still mutated, causing stale `data-dirty`/`data-filled` hooks and unexpectedly enabling `valueMissing` errors on subsequent blur of `required` fields.
