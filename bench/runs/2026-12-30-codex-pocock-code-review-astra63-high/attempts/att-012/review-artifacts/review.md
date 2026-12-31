## Standards

**Documented standard — use the project test renderer** — `packages/react/src/field/control/FieldControl.test.tsx:67, 109, 126, 157, 170, 180, 192`  
`test/README.md:22` requires `createRenderer` from `#test-utils`. The new tests reuse the existing `@mui/internal-test-utils` import, bypassing the project’s async `act` wrapper. Import `createRenderer` from `#test-utils` and await both `renderNonStrict` calls at lines 22 and 67.

**Possible Duplicated Code in field state updates** — `packages/react/src/field/control/FieldControl.tsx:111–112, 149–150`  
Both change paths repeat `setDirty(serializedValue !== (validityData.initialValue ?? ''))` and `setFilled(serializedValue !== '')` with different variable names. A change to one comparison can leave the other path inconsistent. Extract `updateFieldState(value: string)` and keep the event-specific guards at the call sites.

**Possible Duplicated Code in render counting** — `packages/react/src/field/control/FieldControl.test.tsx:26–29, 58–61`  
Both tests repeat `renderCountRef.current += 1` and `return <input {...props} />`. The two tests need to measure renders the same way. Share the input renderer and wrap it in a fresh `vi.fn` for each test.

## Spec

**Focus stays latched after disable or unmount** — `packages/react/src/field/control/FieldControl.tsx:119–123`  
The PR says “A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path.” The autofocus effect only sets focus to true. Without a blur event, both disabling and removing a focused control leave `data-focused` on the surviving root and label. Clear the control’s focus state on disable and unmount, and test both transitions without firing blur.

**Canceled edits still mark the field dirty and filled** — `packages/react/src/field/control/FieldControl.tsx:149–153`  
The PR says “`details.cancel()` in `onValueChange` now stops the internal handling.” Canceling the first edit in an empty uncontrolled input still sets `data-dirty` and `data-filled` before the cancellation check. The new test checks validation alone. Return immediately after `onValueChange` when `details.isCanceled` and assert that both attributes stay absent.

**Controlled inputs lose the native prevention guard** — `packages/react/src/field/control/FieldControl.tsx:144–146`  
The PR describes a guard for “the DOM change event and the controlled prop.” With `onValueChange={setValue}`, the controlled handler returns before checking `defaultPrevented` on the native input event. The matching prop update then runs validation and clears the server error, regressing the behavior covered for uncontrolled inputs at `FieldControl.test.tsx:203–226`. Carry the prevention decision through the matching prop update so it skips validation and error clearing. Cover the controlled case in the existing test.

**Should programmatic changes clear server errors?** — `packages/react/src/field/control/FieldControl.tsx:110`  
The PR leaves this open and says “a programmatic change clears a server error on a Switch but not on an Input.” With a stable `Form.errors` object, changing a named input’s `value` from code calls `clearErrors(name)` and removes its server error. Keep error clearing limited to accepted user edits pending a decision, or document and test the new behavior if it is intentional.

**A keyed reset leaves stale state and pending validation** — `packages/react/src/field/control/FieldControl.tsx:99–105`  
The PR calls out “a form library reset” where “a pending async validator for the old value could still publish.” Start empty, edit the value, then change the control’s key while resetting it to empty under the same `Field.Root`. The mount effect only sets filled to true and `useValueChanged` skips the new instance’s first value. Both `data-filled` and `data-dirty` remain set, and the old validator can mark the reset field invalid. On replacement, reconcile the mounted value with the root’s original baseline, set filled in both directions, and discard pending results for the previous value.

**Serialized props can disagree with the DOM value** — `packages/react/src/field/control/FieldControl.tsx:86–93`  
The PR says “The control now registers the serialized value, so the baseline and the comparison agree.” Changing an empty `type="number"` control named `amount` to `value="-"` leaves its DOM value empty. The effect marks it dirty and filled and calls `validate('-', { amount: '' })` because the form reads the sanitized DOM value. Use the committed input value consistently for baseline capture, dirty and filled checks, and validation.

**Changes before first registration produce inconsistent dirty state** — `packages/react/src/field/control/FieldControl.tsx:105–114`  
The PR says “the baseline and the comparison agree.” When an initially disabled empty control receives `"new"`, the effect marks it dirty before registration captures a baseline. Enabling it registers `"new"` as the initial value without recomputing dirty. Changing away and back to `"new"` now reports the same value as pristine. Defer the dirty comparison until the first baseline is available and reconcile it on registration.

The four existing jsdom suites had 165 passing tests and 4 skips. Separate jsdom tests reproduced the cases above and confirmed that ordinary array updates and resets without a remount work. Browser tests were unavailable.

**Summary** — Standards has 3 findings, led by bypassing the project test renderer. Spec has 7 findings, led by stale async validation after a keyed reset.
