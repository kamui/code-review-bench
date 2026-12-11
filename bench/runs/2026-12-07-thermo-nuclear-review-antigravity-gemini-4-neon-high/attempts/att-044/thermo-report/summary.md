# Thermo Nuclear Review — `mui/base-ui#5460`

Audited range: `30b8ea2004fa999bed151204208676c6c0a9d261..14d39e5d1ad6b7aca2fb067415dba09c6bea219b` (`main...review-head`)

Changed files:
- `packages/react/src/field/control/FieldControl.tsx` (+48 / −20)
- `packages/react/src/field/control/FieldControl.test.tsx` (+149 / −6)

Security, DevEx, and feature-gate checks: No security vulnerabilities, developer-experience regressions, or feature-gate leaks were found in the diff. The core controlled-value synchronization (`serializedValue` registration, `useValueChanged` sync, and early return for controlled `onChange`) is sound and passes the existing field/form/input test suites (12 files, 303 passed). Two functional regressions/correctness bugs were identified in the modified code in `FieldControl.tsx`.

---

## Findings

### 1. Mount `useIsoLayoutEffect` no longer clears `filled` for empty remounted/swapped controls or sets `filled` from `valueProp` when `render` lacks `.value`

**Priority:** Medium  
**File:** `packages/react/src/field/control/FieldControl.tsx` (lines 99–103)

**Evidence traced:**  
Before this PR (`main`, lines 75–82), `FieldControl` synchronized `filled` with:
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
In `review-head` (lines 99–103), this effect was reduced to:
```tsx
useIsoLayoutEffect(() => {
  if (validation.inputRef.current?.value) {
    setFilled(true);
  }
}, [validation.inputRef, setFilled]);
```
Meanwhile, `filled` state is owned by `Field.Root` (`packages/react/src/field/root/FieldRoot.tsx`, line 52), which outlives individual mounted `Field.Control` instances (remounting and swapping controls inside a single `Field.Root` is explicitly supported and tested in `FieldRoot.test.tsx`, lines 1602–1711). On mount of a new `Field.Control`, `useValueChanged(serializedValue, ...)` (`packages/react/src/internals/useValueChanged.ts`, lines 7–16) initializes `valueRef.current` to the mounted `serializedValue` and does not invoke its callback.

**Failure / regression caused:**  
1. **Stale `data-filled` after remounting or swapping to an empty controlled `Field.Control`:** When a `Field.Root` previously held a non-empty `Field.Control` (setting `filled = true`), and the control is either swapped for a new `Field.Control` with `value=""` or unmounted while `value` is reset to `""` and then remounted, neither the mount effect (which only sets `true` when truthy) nor `useValueChanged` (which does not fire on mount) calls `setFilled(false)`. As a result, `data-filled=""` stays latched on `Field.Root`, `Field.Control`, `Field.Label`, `Field.Description`, and `Field.Error` even though the control's value is `""`. Before this PR, the `else if (hasExternalValue && valueProp === '') { setFilled(false); }` branch cleared `data-filled` on mount (matching sibling controls such as `SwitchRoot.tsx:101`, `SelectRoot.tsx:211`, `OTPFieldRoot.tsx:149`, and `NumberFieldRoot.tsx:120`).
2. **Missing initial `data-filled` when `render` attaches `validation.inputRef` to an element without `.value`:** When a controlled `Field.Control` is rendered with a non-empty `value` and a custom `render` wrapper whose forwarded ref element does not expose `.value`, `validation.inputRef.current?.value` is `undefined`, so `data-filled` is omitted on mount (previously covered by `hasExternalValue && valueProp !== ''`), while subsequent updates via `useValueChanged` (line 112) set `setFilled(serializedValue !== '')`, creating an inconsistency between mount and update.

Both behaviors were verified in isolated jsdom tests against `review-head`. Calling `setFilled(Boolean(serializedValue ?? validation.inputRef.current?.value))` (or using `validation.inputRef.current?.value || serializedValue` coerced to boolean) in the mount layout effect fixes both cases while remaining a React no-op (`Object.is(false, false)`) on a fresh empty mount.

---

### 2. Calling `details.cancel()` in `onValueChange` still mutates `dirty`, `filled`, and `markedDirtyRef` on uncontrolled `Field.Control`

**Priority:** Low  
**File:** `packages/react/src/field/control/FieldControl.tsx` (lines 148–156)

**Evidence traced:**  
In `FieldControl`'s `onChange` handler (lines 137–157):
```tsx
onChange(event) {
  const inputValue = event.currentTarget.value;
  const details = createChangeEventDetails(REASONS.none, event.nativeEvent);
  onValueChange?.(inputValue, details);

  // Controlled values sync from the `value` prop instead, so that a value the consumer
  // rejects or rewrites never reaches the field state.
  if (isControlled) {
    return;
  }

  // `validation.change` reads `markedDirtyRef`, so update dirty before validating.
  setDirty(inputValue !== (validityData.initialValue ?? ''));
  setFilled(inputValue !== '');

  // Workaround for https://github.com/react/react/issues/9023
  if (!event.nativeEvent.defaultPrevented && !details.isCanceled) {
    clearErrors(name);
    validation.change(inputValue);
  }
},
```
The newly added `!details.isCanceled` check on line 153 runs only after `setDirty(...)` (line 149) and `setFilled(...)` (line 150) have already executed. Inside `FieldRoot.tsx` (lines 69–78), calling `setDirty(true)` also synchronously and permanently sets `markedDirtyRef.current = true`.

**Failure / break caused:**  
When an uncontrolled `Field.Control` consumer calls `details.cancel()` inside `onValueChange` (which is documented in `createBaseUIEventDetails.ts:66` as "Cancels Base UI from handling the event"), Base UI only skips `clearErrors(name)` and `validation.change(inputValue)` — it still marks the field `data-dirty=""`, marks it `data-filled=""`, and permanently latches `markedDirtyRef.current = true`. As verified in a jsdom test, if a required uncontrolled field with `validationMode="onBlur"` receives a canceled change (`'a'` -> `details.cancel()`) and is then cleared back to `''` and blurred, `useFieldValidation.ts:225` sees `markedDirtyRef.current === true` and reports a `valueMissing` error even though the change that dirtied the field was canceled. Checking `if (details.isCanceled) { return; }` before updating field state would match how `details.isCanceled` cancels internal handling across the rest of Base UI's controls.
