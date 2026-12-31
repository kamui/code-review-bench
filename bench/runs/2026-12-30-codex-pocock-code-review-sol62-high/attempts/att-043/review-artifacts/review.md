## Standards

No documented violations found. Both findings are judgment calls.

- **Possible Duplicated Code** `packages/react/src/field/control/FieldControl.tsx:111` — The controlled path repeats `setDirty(serializedValue !== (validityData.initialValue ?? ''));` and `setFilled(serializedValue !== '');` at line 149 with `inputValue`. The two paths depend on the same baseline and update order. Extract a helper that updates dirty and filled from a string before validation.

- **Possible Duplicated Code** `packages/react/src/field/control/FieldControl.test.tsx:27` — Both render-count tests use `renderCountRef.current += 1; return <input {...props} />;` at lines 27 and 59. Changes to how the tests count renders would need to be made twice. Share a render callback factory that takes the counter.

## Spec

Reviewed against the PR body. The focused jsdom suite passed 26 tests and skipped one.

- **Focus stays latched after removal or disablement** `packages/react/src/field/control/FieldControl.tsx:119` — The PR says “A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path.” Only `onBlur` clears focus, so the mounted `Field.Root` can still display `data-focused` after its focused control disappears or becomes disabled. Clear focus when the focused control unmounts or becomes disabled and test both transitions with the root mounted.

- **Cancellation still updates dirty and filled** `packages/react/src/field/control/FieldControl.tsx:149` — The PR says “`details.cancel()` in `onValueChange` now stops the internal handling.” An uncontrolled change sets dirty and filled before checking `details.isCanceled`. The new cancellation test checks only whether validation ran. Check cancellation before updating either flag and assert that a canceled edit leaves both flags unchanged.

- **Programmatic updates clear server errors** `packages/react/src/field/control/FieldControl.tsx:110` — The open question says “This PR does not, so a programmatic change clears a server error on a Switch but not on an Input.” The controlled callback calls `clearErrors(name)` on every changed value, so a programmatic reset can dismiss a server error. Document the decision to clear errors in the PR and cover it with a controlled reset test, or limit clearing to user edits if the stated behavior is intended.

- **Controlled edits wait for the prop update** `packages/react/src/field/control/FieldControl.tsx:144` — The PR says “`processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice.” The handler returns immediately for controlled inputs. Synchronous echoes validate once, but if the parent delays the update, field state stays stale and a pending validator can publish before the prop commits. Clarify whether validation should wait for the committed value and test a delayed echo with a pending validator. If immediate handling is required, process the edit in the handler and skip the matching prop echo.

**Summary** — Standards had 2 findings, with duplicated field state updates the main concern. Spec had 4 findings, with stale focus after removal or disablement the main concern.
