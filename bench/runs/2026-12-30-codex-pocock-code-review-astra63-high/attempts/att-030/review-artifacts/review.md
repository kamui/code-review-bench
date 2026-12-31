## Standards

No new documented-standard violations. `test/README.md:22` specifies `createRenderer` from `#test-utils`. The new tests reuse the existing `@mui/internal-test-utils` import, which predates this change.

- **Possible Duplicated Code (judgement call)** — `packages/react/src/field/control/FieldControl.tsx:111–112, 149–150`. The controlled path calls `setDirty(serializedValue !== (validityData.initialValue ?? ''))` and `setFilled(serializedValue !== '')`. The uncontrolled path repeats both comparisons with `inputValue`. The two paths can drift if the baseline or empty-value rules change. Extract a local helper for these two updates and keep the validation guards separate.

- **Possible Duplicated Code (judgement call)** — `packages/react/src/field/control/FieldControl.test.tsx:26–29, 58–61`. Both render-count tests repeat `renderCountRef.current += 1` followed by `return <input {...props} />`. A shared counting callback could keep the measurements consistent.

## Spec

- **Focus stays set after disablement or removal** — `packages/react/src/field/control/FieldControl.tsx:119–123, 158–163`. The PR says “A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path.” Only `onBlur` clears focus. In both cases, the surviving root and label retained `data-focused` in jsdom. Clear the field’s focus when the focused control becomes disabled or unmounts.

- **Cancellation still changes field state** — `packages/react/src/field/control/FieldControl.tsx:148–155`. The PR says “`details.cancel()` in `onValueChange` now stops the internal handling.” The uncontrolled handler calls `setDirty` and `setFilled` before checking `details.isCanceled`. A canceled edit on an empty field sets both `data-dirty` and `data-filled` even though validation is skipped. Return on cancellation before either update and extend `FieldControl.test.tsx:189–201` to check both attributes.

- **Prevented controlled edits still validate and clear errors** — `packages/react/src/field/control/FieldControl.tsx:105–115, 142–153`. The PR says “`processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice.” The controlled handler returns before checking `event.nativeEvent.defaultPrevented`. With `onValueChange={setValue}`, the prop update ran validation once and removed the server error despite the prevented input event. Carry the prevention decision through the matching prop update and cover the controlled case alongside `FieldControl.test.tsx:203–226`.

- **An empty replacement control inherits `data-filled`** — `packages/react/src/field/control/FieldControl.tsx:99–105`. The PR describes a reset that “updated the input text but not filled, dirty, or validity”. The mount effect only calls `setFilled(true)`, and `useValueChanged` skips the initial value. Replacing a populated control with a keyed `value=""` control under the same root leaves the empty field marked as filled. Restore the explicit empty-value reset on mount and test replacement under a persistent root.

- **Open question about server errors** — `packages/react/src/field/control/FieldControl.tsx:110`. The PR says “This PR does not, so a programmatic change clears a server error on a Switch but not on an Input.” The new `clearErrors(name)` call also clears the Input’s server error on a programmatic value change. Should Input match Switch here? If so, update the PR description and add a test for that behavior.

The three existing jsdom suites passed with 117 tests and 4 skips. Five of seven scratch checks reproduced the four issues above, including both focus cases. The other two confirmed that programmatic changes clear server errors and that a controlled reset prevents an older async validator from publishing.

**Summary** — Standards had 2 judgement calls, chiefly duplicated field-state updates. Of 5 Spec findings (including 1 open question), the most consequential was that prevented controlled edits clear server errors and trigger validation.
