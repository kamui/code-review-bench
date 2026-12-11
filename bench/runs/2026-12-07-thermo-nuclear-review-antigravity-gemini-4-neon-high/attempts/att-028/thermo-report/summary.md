# Thermo Nuclear Review — `mui/base-ui#5460`

Audited range: `30b8ea2004fa999bed151204208676c6c0a9d261..14d39e5d1ad6b7aca2fb067415dba09c6bea219b` (`packages/react/src/field/control/FieldControl.tsx`, `packages/react/src/field/control/FieldControl.test.tsx`).

---

## Findings

### 1. [Medium] Composed `<Input />` / `<Field.Control />` inside composite field controls triggers duplicate and wrong-typed validation via `useValueChanged`

- **Priority:** Medium
- **File:** `packages/react/src/field/control/FieldControl.tsx` (lines 105–115)
- **Evidence:**
  - `Input` (`packages/react/src/input/Input.tsx:16`) is a direct wrapper around `<Field.Control />`.
  - Base UI explicitly supports composing `<Input />` via the `render` prop on composite inputs inside `<Field.Root>`, such as `<Combobox.Input render={<Input />} />` (tested in `packages/react/src/combobox/root/ComboboxRoot.test.tsx:9126-9162`), `<Autocomplete.Input render={<Input />} />`, and `<NumberField.Input render={<Input />} />`.
  - In `packages/react/src/combobox/input/ComboboxInput.tsx:453-459`, `FieldRootContext` is only isolated to `DEFAULT_FIELD_ROOT_CONTEXT` when `hasPositionerParent` is true (input inside a popup). For inline inputs (`hasPositionerParent === false`), `ComboboxInput` passes its controlled string `inputValue` (`ComboboxInput.tsx:200`) into `<Input />` (`FieldControl`) while sharing the parent `<Field.Root>` context. Similarly, `NumberFieldInput` (`packages/react/src/number-field/input/NumberFieldInput.tsx:118`) passes its formatted string `inputValue` into `<Input />`.
  - Before this PR, `FieldControl` only ran `clearErrors`, `setDirty`, and `validation.change` in DOM `onChange`, so programmatic `inputValue` updates driven by the parent composite control (selecting an option, controlled `Combobox.Root` value changes, `NumberField.Increment`/`Decrement`, popup close resetting search text) did not trigger `FieldControl` validation.
  - With the new `useValueChanged(serializedValue, ...)` in `FieldControl.tsx:105-115`, every `inputValue` update on the composed `<Input />` now invokes `clearErrors(name)`, `setDirty(...)`, `setFilled(...)`, and `validation.change(serializedValue)` against the parent `<Field.Root>`, conflicting with the parent control's own `useValueChanged` (`AriaCombobox.tsx:1055-1079`, `NumberFieldInput.tsx:101-110`).
- **Failure / Break:**
  - **False invalidation and wrong-typed validator arguments on `<Combobox.Root>` with object items:** When a controlled `<Combobox.Root value={val}>` changes to an object item (e.g., `{ id: 1, label: 'France' }`), `AriaCombobox`'s `useValueChanged(selectedValue)` validates the object and calls `syncInputToSelectedLabel()` (`AriaCombobox.tsx:1047-1067`), updating `inputValue` to `'France'` on the next render. `FieldControl`'s `useValueChanged(serializedValue)` then runs **last** with the string `'France'`, calling `validate('France', formValues)`, overwriting `validityData`, and marking a valid field invalid (or throwing if `validate` expects the object item). Even on uncontrolled option click, `validate` is invoked twice—first with `'France'` (string) and then with `{ id: 1, label: 'France' }`.
  - **Duplicate and corrupted validation on `Combobox` (multiple), `Autocomplete`, and `NumberField`:** In `Combobox` multiple mode, selecting an option clears `inputValue` to `''`, causing `FieldControl` to validate `''` alongside `['France']`. In `Autocomplete`, clicking an option invokes `validate` twice (`['France', 'France']`). In `NumberField` with `<NumberField.Input render={<Input />} />`, clicking increment/decrement calls `validate` with the locale-formatted string (e.g., `'1,001'`) in addition to the numeric value (`1001`).

---

### 2. [Medium] Disabled controlled `Field.Control` validates and displays `Field.Error` on programmatic updates, and simultaneous enable + value change permanently corrupts `validityData.initialValue`

- **Priority:** Medium
- **File:** `packages/react/src/field/control/FieldControl.tsx` (lines 90–115)
- **Evidence:**
  - `FieldControl.tsx:90-97` passes `!disabled` as the `enabled` flag to `useRegisterFieldControl`, so while `disabled` is `true`, `useRegisterFieldControl` (`packages/react/src/internals/field-register-control/useRegisterFieldControl.ts:24-27`) unregisters the control and `captureInitialValue` (`packages/react/src/internals/field-register-control/useFieldControlRegistration.ts:91-102`) does not run (`initialValueCapturedRef.current` stays `false` and `validityData.initialValue` stays `null`).
  - However, `useValueChanged(serializedValue, ...)` (`FieldControl.tsx:105-115`) runs unconditionally without checking `disabled`.
  - When `disabled` is set on `<Field.Control disabled />` (rather than `<Field.Root disabled>`, a supported pattern tested in `Form.test.tsx:427-510`), `FieldRoot`'s `fieldState.disabled` is `false`, so `FieldError` (`packages/react/src/field/error/FieldError.tsx:48-54`) does not suppress errors written to `validityData`.
  - Furthermore, when a controlled `<Field.Control>` mounts with `disabled={true}` (e.g., during async data loading) and then transitions to `disabled={false}` in the same render that `value` is populated (e.g., `setDisabled(false); setValue('loaded')`):
    1. `useRegisterFieldControl`'s layout effect runs first, sets `initialValueCapturedRef.current = true`, and queues the functional update `setValidityData(prev => ({ ...prev, initialValue: 'loaded' }))`.
    2. `useValueChanged`'s layout effect runs immediately after in the same commit before `FieldRoot` re-renders. It reads the stale `validityData.initialValue` (`null`), calls `setDirty('loaded' !== '')` (marking the newly loaded baseline dirty), and calls `validation.change('loaded')`.
    3. In `validationMode="onChange"` (or whenever `commit` publishes validity), `useFieldValidation.ts:302-313` calls `setValidityData({ ..., initialValue: validityData.initialValue })` as a non-functional state replacement with the stale `null`, overwriting the queued `initialValue: 'loaded'` update while `initialValueCapturedRef.current` remains `true`.
- **Failure / Break:**
  - Changing `value` programmatically on a disabled `<Field.Control disabled value={value} />` now runs `validate`, sets `data-invalid` on `<Field.Root>`, and renders `<Field.Error>` for a disabled control that is unregistered from the form.
  - Enabling an initially-disabled controlled `<Field.Control>` in the same render as populating its initial value marks the field dirty immediately and, under `validationMode="onChange"`, permanently corrupts `validityData.initialValue` to `null` for the lifetime of `<Field.Root>`—subsequent edits that return to `'loaded'` never clear `data-dirty`, whereas clearing the input to `''` erroneously clears `data-dirty`. (Before this PR, neither failure occurred because programmatic `value` changes did not trigger `setDirty` or `validation.change`.)

---

### 3. [Medium] Removing `setFilled(false)` and the external `valueProp` check from the mount layout effect breaks `data-filled` on control swaps and custom `render` wrappers

- **Priority:** Medium
- **File:** `packages/react/src/field/control/FieldControl.tsx` (lines 99–103)
- **Evidence:**
  - Before this PR, `FieldControl.tsx:75-82` ran:
    ```tsx
    useIsoLayoutEffect(() => {
      const hasExternalValue = valueProp != null;
      if (validation.inputRef.current?.value || (hasExternalValue && valueProp !== '')) {
        setFilled(true);
      } else if (hasExternalValue && valueProp === '') {
        setFilled(false);
      }
    }, [validation.inputRef, setFilled, valueProp]);
    ```
  - This PR replaces it (`FieldControl.tsx:99-103`) with:
    ```tsx
    useIsoLayoutEffect(() => {
      if (validation.inputRef.current?.value) {
        setFilled(true);
      }
    }, [validation.inputRef, setFilled]);
    ```
  - `useValueChanged(serializedValue, ...)` does not fire on mount, so initial `filled` synchronization relies solely on lines 99–103.
  - Swapping or remounting controls within the same `<Field.Root>` is an explicitly supported pattern (`packages/react/src/field/root/FieldRoot.test.tsx:1602-1688`), and sibling controls (`SwitchRoot.tsx:101`, `SelectRoot.tsx:211`, `OTPFieldRoot.tsx:149`) call `setFilled(boolean)` unconditionally on mount rather than only setting `true`.
- **Failure / Break:**
  - **Stale `data-filled` on control swap/remount:** When a filled control inside `<Field.Root>` (e.g., `<Field.Control key="a" value="hello" />`) is replaced or remounted by an empty controlled `<Field.Control key="b" value="" />`, `validation.inputRef.current?.value` is `''`, `setFilled(false)` is never called, and `<Field.Root>`, `<Field.Control>`, `<Field.Label>`, and `<Field.Description>` remain stuck with `data-filled=""` even though the active control is empty.
  - **Missing `data-filled` on mount for custom `render` wrappers:** When `<Field.Control value="hello" render={<CustomWrapper />} />` forwards its ref to a wrapper element (e.g., `<div>`) that does not have a `.value` property, `validation.inputRef.current?.value` is `undefined`, so `data-filled` is not applied on mount—even though subsequent `value` updates do set `data-filled` via `useValueChanged` using `serializedValue !== ''`.

---

### 4. [Low] Calling `details.cancel()` in `onValueChange` on an uncontrolled `Field.Control` still mutates `dirty`, `markedDirtyRef`, and `filled`

- **Priority:** Low
- **File:** `packages/react/src/field/control/FieldControl.tsx` (lines 137–157)
- **Evidence:**
  - `createBaseUIEventDetails.ts:66-68` defines `details.cancel()` as `"Cancels Base UI from handling the event."`
  - In the modified `onChange` handler (`FieldControl.tsx:137-157`), `setDirty(inputValue !== (validityData.initialValue ?? ''))` and `setFilled(inputValue !== '')` execute on lines 149–150 **before** the `if (!event.nativeEvent.defaultPrevented && !details.isCanceled)` guard on line 153.
  - `setDirty(true)` (`packages/react/src/field/root/FieldRoot.tsx:74-76`) also synchronously mutates `markedDirtyRef.current = true`, which controls whether `valueMissing` is surfaced in `useFieldValidation.ts:225`.
- **Failure / Break:**
  - When a consumer cancels an uncontrolled change via `onValueChange={(value, details) => details.cancel()}`, `clearErrors` and `validation.change` are skipped, but Base UI still marks the field `data-dirty=""`, sets `data-filled=""`, and latches `markedDirtyRef.current = true` so subsequent blur/submit checks treat the canceled input as dirty.

---

### 5. [Low] `isControlled` (`valueProp !== undefined`) and `serializedValue` (`value == null`) disagree on runtime `null` values, dropping all field state syncing

- **Priority:** Low
- **File:** `packages/react/src/field/control/FieldControl.tsx` (lines 83–86, 105–115, 144–146)
- **Evidence:**
  - Line 83 defines `const isControlled = valueProp !== undefined;`, which evaluates to `true` when a JavaScript or untyped caller passes `value={null}`.
  - Line 86 defines `const serializedValue = value == null ? undefined : String(value);`, which evaluates to `undefined` for `value={null}`.
  - Line 144 (`if (isControlled) { return; }`) skips all `onChange` field state updates, while line 106 (`if (serializedValue === undefined) { return; }`) skips all `useValueChanged` field state updates.
- **Failure / Break:**
  - Although React and TypeScript discourage passing `null` to `<input value={...} />`, if an untyped consumer transitions `value` from `'hello'` to `null`, `useValueChanged` returns early and leaves `data-filled`, `data-dirty`, errors, and validity stale. If mounted with `value={null}`, typing into the input triggers `onChange` (which returns early because `isControlled` is `true`) without ever triggering `useValueChanged` (which returns early because `serializedValue` is `undefined`), regressing uncontrolled fallback syncing compared to before this PR.
