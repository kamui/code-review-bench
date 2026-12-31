## Standards

No documented violations found in `CONTRIBUTING.md`.

- `packages/react/src/field/control/FieldControl.tsx:111` Possible Duplicated Code (judgment call). Lines 111–112 and 149–150 repeat `setDirty(serializedValue !== (validityData.initialValue ?? ''))` and `setFilled(serializedValue !== '')` with `inputValue` in the second path. The two paths must apply the same dirty and filled rules. Extract a shared function that updates both flags from a string.

- `packages/react/src/field/control/FieldControl.test.tsx:26` Possible Duplicated Code (judgment call). Lines 26–29 and 58–61 repeat `renderCountRef.current += 1` followed by `return <input {...props} />`. The two render-count tests depend on identical instrumentation. Use a shared render callback factory that accepts the counter.

## Spec

- `packages/react/src/field/control/FieldControl.tsx:119` Focused state survives unmount or disable. The PR says “A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path.” Lines 119–123 only set focus on autofocus. If blur never fires, the surviving `Field.Root` retains `data-focused` after the control disappears or becomes disabled. Clear focus when the focused control unregisters or becomes disabled and test both transitions with the root mounted.

- `packages/react/src/field/control/FieldControl.tsx:149` Cancellation still updates uncontrolled field state. The PR says “`details.cancel()` in `onValueChange` now stops the internal handling.” Lines 149–155 set dirty and filled before checking `details.isCanceled`. A canceled edit from empty to `a` sets both attributes even though the new validation assertion passes. Return on cancellation before updating either flag and assert both attributes in the cancellation test.

- `packages/react/src/field/control/FieldControl.tsx:110` Controlled echoes bypass event prevention. The PR says “the prop echo does not validate the same keystroke twice.” With `onValueChange={setValue}`, a prevented native input still updates the prop. Lines 142–146 skip the event guard and lines 110–114 clear server errors and validate the echo. The existing prevention test covers only uncontrolled input. Track the prevented or canceled event value and suppress error clearing and validation for its immediate matching echo. Cover the controlled case in the prevention test.

- `packages/react/src/field/control/FieldControl.tsx:110` Should programmatic updates clear server errors? The PR says “This PR does not, so a programmatic change clears a server error on a Switch but not on an Input. I can align it either way.” `clearErrors(name)` now dismisses the server error on every controlled value change, including a reset from code. Confirm the intended behavior, align the PR description with it and cover a programmatic update with a server error present.

- `packages/react/src/field/control/FieldControl.tsx:99` An empty replacement control inherits `data-filled`. The PR says “Setting the value from code, such as a clear button or a form library reset, updated the input text but not filled, dirty, or validity”. Replacing a filled control with a keyed `value=""` control under the same root leaves the root marked filled. Lines 99–103 only set the flag to true, and `useValueChanged` skips the new control’s initial value. The previous effect explicitly cleared the flag. Set filled to false on mount for an empty controlled input and test a keyed replacement under the same root.

Standards — 2 findings, worst is duplicated field-state logic. Spec — 5 findings, worst is stale focus after unmount or disable.
