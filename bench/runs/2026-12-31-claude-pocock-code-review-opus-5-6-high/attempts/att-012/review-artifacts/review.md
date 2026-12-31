# Review of `main...review-head` (14d39e5d1)

The pull request has no originating issue, so the Spec axis uses the PR description. `FieldControl.tsx` means `packages/react/src/field/control/FieldControl.tsx`.

## Standards

No hard violations. There are three judgement calls.

1. **The field-sync sequence is written twice in the same component**

   - **Location:** `FieldControl.tsx:110-114` and `:148-156`
   - **Type:** Judgement call: possible Duplicated Code. It also touches AGENTS.md › Code guidelines, "Avoid duplicating logic where necessary", but that wording is soft and its example is about sharing between components.
   - **Hunks:**

     ```tsx
     clearErrors(name);
     setDirty(serializedValue !== (validityData.initialValue ?? ''));
     setFilled(serializedValue !== '');

     validation.change(serializedValue);
     ```

     ```tsx
     // `validation.change` reads `markedDirtyRef`, so update dirty before validating.
     setDirty(inputValue !== (validityData.initialValue ?? ''));
     setFilled(inputValue !== '');

     // Workaround for https://github.com/react/react/issues/9023
     if (!event.nativeEvent.defaultPrevented && !details.isCanceled) {
       clearErrors(name);
       validation.change(inputValue);
     }
     ```
   - **Why it matters:** The dirty baseline (`initialValue ?? ''`), the filled rule and the dirty-before-validate ordering must now stay in step in two places. The comment explaining the ordering sits only on the `onChange` copy. `CheckboxRoot`, `SwitchRoot` and `RadioGroup` keep a single copy inside `useValueChanged`; `FieldControl` can't do quite the same, because uncontrolled input deliberately avoids re-rendering.
   - **Suggested fix:** Extract the dirty/filled pair into a local helper such as `syncValueState(nextValue: string)` and move the ordering comment there. Each caller keeps its own guard around `clearErrors` and `validation.change`.

2. **Two behaviours introduced by the source change have no test**

   - **Location:** `FieldControl.tsx:142-146` and `:90-97`; the tests belong in `FieldControl.test.tsx`
   - **Type:** Judgement call. The standard is AGENTS.md › Testing, "writing new tests where applicable". The commit adds many tests, so this is a partial gap.
   - **Hunks:**

     ```tsx
     // Controlled values sync from the `value` prop instead, so that a value the consumer
     // rejects or rewrites never reaches the field state.
     if (isControlled) {
       return;
     }
     ```

     ```tsx
     useRegisterFieldControl(
       validation.inputRef,
       id,
       serializedValue,
     ```
   - **Why it matters:** Handling rejected or rewritten values is the stated reason for the early return, but no test under `field`, `form` or `input` has a parent that ignores or transforms the value. The registered value is also passed to `validate` on form submit and `actionsRef.validate()`, so `value={5}` now passes `'5'` where it used to pass `5`; the numeric test asserts only `data-dirty`.
   - **Suggested fix:** Add one test where `onValueChange` ignores the value and one where it rewrites it (for example, uppercases it), asserting `data-dirty`, `data-filled` and the `validate` argument. Add another that calls `actionsRef.validate()` with a numeric value and asserts the argument type.

3. **The comment on `serializedValue` understates what it affects**

   - **Location:** `FieldControl.tsx:85-86`
   - **Type:** Judgement call, minor. No documented rule or baseline smell covers it exactly; the nearest is Mysterious Name.
   - **Hunk:**

     ```tsx
     // The DOM value is always a string, so dirty comparisons must serialize the controlled value.
     const serializedValue = value == null ? undefined : String(value);
     ```
   - **Why it matters:** The value is also the registered field value, the captured `initialValue` baseline, the change-detection key and the `validate` argument. Someone trusting the comment could pass the raw `value` back to `useRegisterFieldControl`, which would make the baseline a number and break the numeric dirty check again.
   - **Suggested fix:** Reword it, for example: "The DOM value is always a string, so the registered value, dirty baseline and validation must all use the serialized controlled value."

## Spec

The two headline bugs are fixed for ordinary controlled string, number and array values. However, the code diverges from the description: one stated fix is absent, one is partial, and two statements describe code that isn't there. The new sync path also breaks several cases that worked on `main`.

"Reproduced" means the scenario was run in jsdom against both head and `main`. The existing `FieldControl.test.tsx` passes on head (26 passed, 1 skipped).

### (a) Missing or partial

1. **The `data-focused` latch fix is not implemented**

   - **Location:** `FieldControl.tsx:119-123, 158-163`
   - **Spec:** "A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path."
   - **What the code does:** `setFocused(false)` is still called only from `onBlur`. The diff moves the autofocus effect but adds no unmount cleanup and no reaction to `disabled`.
   - **Scenario:** Focus the control, then disable it, disable the root, or unmount it. The root keeps `data-focused` in all three cases, exactly as on `main`.
   - **Status:** Reproduced.
   - **Why it matters:** This is a claimed fix with no code behind it, and no test covers it.
   - **Suggested fix:** Add a layout effect that calls `setFocused(false)` when `disabled` becomes true, and on unmount if this control held focus, with tests. Otherwise drop the claim.

2. **`details.cancel()` stops only part of the internal handling**

   - **Location:** `FieldControl.tsx:139-156`
   - **Spec:** "`details.cancel()` in `onValueChange` now stops the internal handling. It was ignored."
   - **Uncontrolled:** `isCanceled` guards only `clearErrors` and `validation.change`. `setDirty` and `setFilled` run first, so a cancelled change still sets `data-dirty` and `data-filled`.
   - **Controlled:** The handler returns before reading `isCanceled`. With `(v, d) => { setValue(v); d.cancel(); }`, the prop echo still clears the server error, sets dirty and filled, and calls `validate` once. That matches `main`, so cancel is still ignored there.
   - **Related regression:** Controlled inputs now bypass the native `defaultPrevented` guard too. For a prevented `input` event, `main` kept the server error and made no `validate` calls; head clears the error and validates once.
   - **Status:** Reproduced.
   - **Why it matters:** Cancelling works only for uncontrolled validation. The new test asserts only that `validate` isn't called on an uncontrolled control, so it hides the partial behaviour.
   - **Suggested fix:** Return right after `onValueChange` if `details.isCanceled`. For controlled inputs, record the cancelled or prevented value so its echo is skipped. If dirty and filled are meant to track the DOM text after a cancel, say so in the description.

### (b) Not asked for

1. **`clearErrors(name)` runs on programmatic changes, although the description says it does not**

   - **Location:** `FieldControl.tsx:110`
   - **Spec:** "The sibling controls also call `clearErrors(name)` when their value changes. This PR does not, so a programmatic change clears a server error on a Switch but not on an Input. I can align it either way."
   - **What the code does:** The `useValueChanged` callback calls `clearErrors(name)` first. With `<Form errors={{ f: 'server' }}>` and a button that sets the value, the error disappears on head and stays on `main`.
   - **Status:** Reproduced.
   - **Why it matters:** The author left this as an open decision, but the code has already made it. A reviewer answering the question would be working from a false premise.
   - **Suggested fix:** Either remove the call from the programmatic path and keep it for user edits, or keep it, update the description and add a test. Keeping it matches the sibling controls.

2. **`processedValueRef` does not exist; a different design with different behaviour shipped**

   - **Location:** `FieldControl.tsx:142-146`
   - **Spec:** "`processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice."
   - **What the code does:** There is no such ref in the source. The change handler returns early when `isControlled`, so all field state comes from the prop.
   - **Behaviour change:** An edit the consumer rejects (prop unchanged) no longer sets dirty, clears errors or validates. On `main` it did all three. The code comment presents this as intentional, but the description never mentions it.
   - **Status:** Reproduced.
   - **Why it matters:** The design is reasonable, but it is the direct cause of (c)1 and (c)2, which the described design would largely avoid.
   - **Suggested fix:** Implement the described guard, or rewrite the description and fix (c)1 and (c)2.

### (c) Implemented, but wrong

1. **A control whose `value` starts `undefined` stops syncing after the first keystroke (regression)**

   - **Location:** `FieldControl.tsx:83-86, 105-108, 144-146`
   - **Spec:** "`Field.Control` was the only Field control that ignored controlled value changes."
   - **What the code does:** `useControlled` fixes its mode on first render, so `valueUnwrapped` stays `undefined`. `isControlled` is recomputed from the prop and becomes true after the first keystroke. From then on the handler returns early and `serializedValue` is always `undefined`, so neither path runs.
   - **Scenario:** `useState<string>()` with `validationMode="onChange"`, typing `a`, `ab`, then clearing.
     - **`main`:** `validate` receives `a`, `ab` and `''`. The error for `ab` shows, and filled and dirty clear at the end.
     - **Head:** `validate` receives only `a`. No error ever shows, and dirty and filled stay set on an empty input.
   - **Status:** Reproduced.
   - **Why it matters:** React warns about this pattern, but it is common (form libraries without default values) and it worked on `main`. Validation now silently stops.
   - **Suggested fix:** Derive the early return and `serializedValue` from the same source, for example `valueProp` directly. Then add the echo guard, because the first keystroke would otherwise go through both paths.

2. **Clearing to `undefined` or `null` leaves the field stale (regression)**

   - **Location:** `FieldControl.tsx:86, 106-108, 144-146`
   - **Spec:** "Setting the value from code, such as a clear button or a form library reset, updated the input text but not filled, dirty, or validity"
   - **What the code does:** The change handler returns early because the control is still controlled at that moment. The echo then returns early because `serializedValue` is `undefined`.
   - **Scenario:** `onValueChange={(v) => setValue(v || undefined)}`, and the user empties the input. `v || null` behaves the same way.
     - **`main`:** filled clears and the validator's "needed" error appears.
     - **Head:** the input is empty, but `data-filled` and the old validity remain, and `validate('')` is never called.
   - **Status:** Reproduced.
   - **Why it matters:** This is the stale state the PR set out to remove, now triggered by a user edit. An emptied field can keep reading as valid.
   - **Suggested fix:** On a transition from a defined value to nullish, sync from the live DOM value instead of returning.

3. **Filled is stale or missing at mount, because the mount effect ignores the `value` prop (regression)**

   - **Location:** `FieldControl.tsx:99-103`
   - **Spec:** "updated the input text but not filled, dirty, or validity"
   - **What the code does:** The effect on `main` also read `valueProp` and called `setFilled(false)` for `''`. Head only ever sets `true`, and `useValueChanged` does not fire on mount.
   - **Reset by key:** Call `setValue('')` together with a new `key` on `Field.Control`. Head keeps `data-filled` on an empty input; `main` clears it. Clearing the value while the control is unmounted, then remounting, gives the same result.
   - **Custom `render`:** If `render` returns an element with no native `.value`, `value="x"` is not marked filled on mount. On `main` it was.
   - **Status:** Reproduced.
   - **Why it matters:** Resetting a control by changing its `key` leaves an empty input marked as filled, which breaks styling such as floating labels.
   - **Suggested fix:** On mount, set filled from `serializedValue` when controlled and from the DOM value otherwise, and allow it to set `false`.

4. **Loading a value into a disabled control marks it dirty and can lose the baseline (regression)**

   - **Location:** `FieldControl.tsx:105-115`, with `captureInitialValue` in `packages/react/src/internals/field-register-control/useFieldControlRegistration.ts` and `packages/react/src/field/root/useFieldValidation.ts:302-313`
   - **Spec:** "The control now registers the serialized value, so the baseline and the comparison agree."
   - **What the code does:** A disabled control is not registered, so `initialValue` is still `null` when the loaded value arrives. The callback compares against `''` and sets dirty.
   - **Scenario:** The control is disabled with `value=""` while fetching, then gets `value="loaded"` and is enabled in the same update.
     - **Default mode:** the untouched field shows `data-dirty` until the user edits it and restores the value.
     - **`validationMode="onChange"`:** `commit` also overwrites the just-captured baseline with `null`. Restoring `loaded` then reads dirty and emptying the field reads pristine. `validate` also runs on load.
     - **`main`:** correct in both modes.
   - **Status:** Reproduced.
   - **Why it matters:** Disabling a control while its value loads is a common form pattern. Switch already behaves this way on `main`, so this is a shared flaw that Input newly inherits.
   - **Suggested fix:** Skip dirty and validation while no baseline has been captured, and have `commit` preserve `prev.initialValue` through a functional update. The second part would fix the siblings' lost baseline too.

5. **`NaN` reaches validators as the string `"NaN"` (minor regression)**

   - **Location:** `FieldControl.tsx:86, 114`
   - **Spec:** "The control now registers the serialized value, so the baseline and the comparison agree."
   - **What the code does:** With `type="number"` and `onValueChange={(v) => setValue(parseFloat(v))}`, emptying the input calls `validate("NaN")`. `main` passed `""`.
   - **Status:** Reproduced.
   - **Why it matters:** An "is it empty?" validator passes on an empty input. Severity is low, since React already warns about `NaN` as a value.
   - **Suggested fix:** Treat `NaN` as `''` when serializing.

6. **Submit-time `validate` now receives the serialized value (undocumented side effect)**

   - **Location:** `FieldControl.tsx:90-97`
   - **Spec:** "The control now registers the serialized value, so the baseline and the comparison agree."
   - **What the code does:** For `value={5}`, `validate` on submit now receives `"5"` where `main` passed the number `5`. This follows from registering the serialized value.
   - **Status:** Reproduced.
   - **Why it matters:** It matches what on-change validation already passed, but it will break submit-time validators that check `typeof value === 'number'` or `Array.isArray(value)`.
   - **Suggested fix:** Document the change in the description.

## Summary

**Standards:** 3 findings, worst is the duplicated field-sync sequence (judgement call). **Spec:** 10 findings, worst is (c)1, where validation silently stops after the first keystroke when `value` starts `undefined`.
