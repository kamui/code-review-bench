packages/react/src/field/control/FieldControl.tsx:L144-146: 🔴 bug: A controlled `onValueChange={setValue}` echoes prevented or canceled edits into `useValueChanged`, which clears server errors and runs `validate`. Carry `defaultPrevented` and `details.isCanceled` through the matching prop update and skip `clearErrors` and `validation.change` for that update only.

packages/react/src/field/control/FieldControl.tsx:L149-153: 🔴 bug: `details.cancel()` still marks an uncontrolled field dirty and filled, setting `markedDirtyRef` for later required validation. Check `details.isCanceled` before `setDirty` and `setFilled`.

packages/react/src/field/control/FieldControl.tsx:L153: 🟡 risk: Canceling an uncontrolled edit from `a` to `ab` leaves `ab` in the input while a pending validator for `a` can still publish its error. Invalidate pending debounce timers and async results when the DOM value changes without starting another validation.

packages/react/src/field/control/FieldControl.tsx:L99-105: 🔴 bug: Replacing a filled control with a keyed `value=""` control under the same `Field.Root` leaves `data-filled` set because `useValueChanged` skips mount. Call `setFilled(Boolean(validation.inputRef.current?.value))` on mount.

packages/react/src/field/control/FieldControl.tsx:L105-115: 🟡 risk: Replacing a controlled input under the same `Field.Root` resets `useValueChanged` but leaves the previous value’s async validator active. Its error can appear on the replacement. Track the last accepted value on `Field.Root` and call `validation.change` when a replacement mounts with a different value.

packages/react/src/field/control/FieldControl.tsx:L119-123: 🔴 bug: Disabling or unmounting a focused control can skip `onBlur`, leaving `data-focused` on the root and label. Clear focus on disable and unmount when this control owns it.

packages/react/src/field/control/FieldControl.tsx:L144-146: 🔴 bug: Checking a required `type="checkbox"` with `value="yes"` after a failed submit leaves the required error visible because `checked` changes while `value` stays constant. Keep the DOM change path for checkboxes and radios with a fixed submission value.

packages/react/src/field/control/FieldControl.tsx:L114: 🔴 bug: Clearing a required input while changing `dirty` from `false` to `true` marks it valid under `onChange` because validation runs before `Field.Root` updates `markedDirtyRef`. Read the current controlled `dirty` prop during required validation.

packages/react/src/field/control/FieldControl.tsx:L110-114: 🔴 bug: Changing `value` on a disabled `Field.Control` runs `validate` and can display `Field.Error` even after the control unregisters. Skip change validation while disabled and invalidate pending work.

packages/react/src/field/control/FieldControl.tsx:L111-114: 🔴 bug: Enabling an initially disabled control and setting its value in one render lets `onChange` validation overwrite the newly captured `initialValue` with `null`, so returning to that value stays dirty. Defer dirty comparison and validation until the first registration commits its baseline.

packages/react/src/field/control/FieldControl.tsx:L86: 🔴 bug: Setting an email input’s `value` to spaces leaves the DOM and form value empty, but `String(value)` marks the field filled and passes spaces to `validate`. Use the committed input’s `.value` for the baseline, dirty and filled state, and validation.
