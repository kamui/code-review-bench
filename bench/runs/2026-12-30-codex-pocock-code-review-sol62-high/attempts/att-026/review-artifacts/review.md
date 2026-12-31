## Standards

No documented violations found in `CONTRIBUTING.md`.

- **`packages/react/src/field/control/FieldControl.tsx:110–114, 149–155`** — **Possible Duplicated Code (judgment call).** Both paths run `setDirty(serializedValue !== (validityData.initialValue ?? '')); setFilled(serializedValue !== '');` with `inputValue` substituted in the event handler. The two paths can drift when the dirty or filled rules change. Extract the two state updates into a shared function and keep the event guards at the call site.

- **`packages/react/src/field/control/FieldControl.test.tsx:26–41, 58–76`** — **Possible Duplicated Code (judgment call).** Both render tests repeat `renderCountRef.current += 1; return <input {...props} />;` and the same `a`, `ab`, `abc` change sequence. Changes to the measurement setup could make the two tests count different work. Share the render counter and typing sequence while keeping each test’s assertions local.

## Spec

- **`packages/react/src/field/control/FieldControl.tsx:119–123`** — **Focus stays latched after disabling or unmounting.** The PR says “A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path.” The effect only sets focus on autofocus. Only `onBlur` clears it, so a surviving `Field.Root` can still report focus after the control disappears or becomes disabled. Clear focus on disable and unmount when this control owns focus. Test both transitions with the root still mounted.

- **`packages/react/src/field/control/FieldControl.tsx:149–155`** — **Canceled uncontrolled edits still change dirty and filled state.** The PR says “`details.cancel()` in `onValueChange` now stops the internal handling.” Typing into an empty uncontrolled field sets `data-dirty` and `data-filled` before the cancellation check. The new test checks only validation. Return on cancellation before either state update and assert both attributes in the cancellation test.

- **`packages/react/src/field/control/FieldControl.tsx:144–146`** — **Controlled edits bypass the event guard.** The PR says “`processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice.” If the parent echoes the input value after a native `preventDefault()` or `details.cancel()`, the prop effect clears errors and validates the prevented edit. The existing prevention test covers only uncontrolled inputs. Track the prevented or canceled value and skip the corresponding echo’s blocked updates. Expire the guard so later programmatic changes still sync.

- **`packages/react/src/field/control/FieldControl.tsx:99–105`** — **An empty replacement control can inherit stale field state.** The PR describes a reset that “updated the input text but not filled, dirty, or validity”. Replacing a filled control with a keyed `value=""` control under the same root leaves `data-filled` set. The previous effect cleared it for an empty controlled value. The new mount effect only sets it to true, and `useValueChanged` skips the initial render, so dirty state and pending validation can also survive the reset. Set filled in both directions on mount and reconcile replacement values against the retained field baseline and validation state. Test a keyed reset under a persistent root.

The focused Field.Control jsdom suite passed 26 tests and skipped one.

Standards — 2 judgment calls, most significant is duplicated field state updates. Spec — 4 findings, most significant is controlled edits bypassing prevention and clearing errors.
