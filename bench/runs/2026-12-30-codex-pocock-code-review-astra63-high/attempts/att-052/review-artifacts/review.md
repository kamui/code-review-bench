## Standards

No documented standard violations found. Both findings are judgment calls.

- **Possible Duplicated Code** (`packages/react/src/field/control/FieldControl.tsx:110–114, 148–155`). The controlled path calls `setDirty(serializedValue !== (validityData.initialValue ?? ''))` and `setFilled(serializedValue !== '')`. The uncontrolled path repeats both with `inputValue`, so changes to the state rules have to stay in sync. Consider sharing these setters in a local helper, keeping cancellation checks at the call site and updating dirty before validation.

- **Possible Duplicated Code** (`packages/react/src/field/control/FieldControl.test.tsx:26–29, 58–61`). Both render-count tests repeat `renderCountRef.current += 1` and `return <input {...props} />`. Consider sharing a render callback factory so both tests keep counting renders at the same boundary.

## Spec

- **Missing focus cleanup** (`packages/react/src/field/control/FieldControl.tsx:119–123`). The PR says “A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path.” Only blur clears focus. Disabling or removing the focused control leaves `data-focused` on the surviving root and label. Clear focus when the focused control is disabled or unmounted and test both transitions without a blur event.

- **Incomplete cancellation** (`packages/react/src/field/control/FieldControl.tsx:148–153`). The PR says “`details.cancel()` in `onValueChange` now stops the internal handling.” A canceled uncontrolled edit still sets `data-dirty` and `data-filled` because both setters run before the cancellation check. Return on cancellation before either setter and assert both attributes in the cancellation test.

- **Prevented controlled edits still validate** (`packages/react/src/field/control/FieldControl.tsx:105–114, 142–145`). The PR says “`processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice.” The controlled path validates once even when the native event was prevented. With `onValueChange={setValue}`, the prop effect loses `nativeEvent.defaultPrevented`, calls `validate` and removes the server error. The existing prevented-input test only covers uncontrolled edits. Skip validation and error clearing for the matching prevented echo while allowing later programmatic updates. Add a controlled version of that test.

- **Empty replacement controls retain filled state** (`packages/react/src/field/control/FieldControl.tsx:99–105`). The PR says “Setting the value from code … updated the input text but not filled, dirty, or validity …” Replacing a prefilled keyed control with `value=""` under the same root leaves `data-filled` set. The mount effect only sets `true` and `useValueChanged` skips mount. Set filled from the current DOM value in both directions on mount.

- **First enable can lose the dirty baseline** (`packages/react/src/field/control/FieldControl.tsx:90–114`). The PR says “The control now registers the serialized value, so the baseline and the comparison agree.” Mount a disabled control with `value="a"`, then enable it and set `value="b"` in one render with `validationMode="onChange"`. Registration queues the first baseline, but validation overwrites it with the previous `null`. Returning to `"b"` stays dirty and clearing the field makes it pristine. Preserve the newly captured baseline when publishing validity and use it for the first dirty comparison.

- **Should programmatic changes clear server errors?** (`packages/react/src/field/control/FieldControl.tsx:110`). The PR says “This PR does not, so a programmatic change clears a server error on a Switch but not on an Input.” The effect calls `clearErrors(name)` on every controlled value change, so a programmatic reset removes the server error. The PR leaves this choice open. Confirm the intended behavior and cover it with a test. If server errors should persist through resets, limit clearing to user edits.

**Additional jsdom finding**

- **The stringified prop can differ from the input value** (`packages/react/src/field/control/FieldControl.tsx:85–86, 110–114`). The PR says “The control now registers the serialized value, so the baseline and the comparison agree.” Changing a text input from `"a"` to `"\n"` leaves its DOM value empty, but `String(value)` retains the newline. In jsdom the field stayed filled and `validate` received `"\n"`. Use the input’s normalized value consistently for the baseline, filled and dirty checks, and validation.

The four existing jsdom suites passed 165 tests and skipped four. Separate scratch tests reproduced the issues above and confirmed that array values return to a clean state and a programmatic clear suppresses stale async validation results.

**Summary** — Standards has 2 judgment calls, chiefly duplicated field-state updates. Spec has 7 findings including 1 open question. The most consequential is that prevented controlled edits still validate and clear server errors.
