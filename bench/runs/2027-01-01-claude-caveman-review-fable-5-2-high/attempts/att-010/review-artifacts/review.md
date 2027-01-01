Existing `FieldControl`, `Input` and `Form` jsdom tests pass on head (89 passed, 1 skipped). Each behaviour below was reproduced with scratch jsdom tests against both `main` and head.

`packages/react/src/field/control/FieldControl.tsx:L144-146: 🟡 risk: controlled sync now runs only in the `useValueChanged` layout effect, so `validation.change` → `setValidityData` forces a second sync render per keystroke whenever `shouldValidateOnChange()` is true (`validationMode="onChange"`: 4 renders for 2 keystrokes, 2 on main). Handle the change in `onChange` (batched with the consumer's `setValue`) and skip the prop echo in the effect with the `processedValueRef` guard the PR body describes.`

`packages/react/src/field/control/FieldControl.tsx:L110: 🟡 risk: `clearErrors(name)` fires on every programmatic value change, but the PR body says this PR does not call it. `<Form errors>` set in one commit, value restored/reset in a later commit → server error wiped unseen (same-commit errors+value survives; main kept the error). Pick one: drop it from the effect and clear in `onChange` before the `isControlled` return, or keep it and fix the body + add a test.`

`packages/react/src/field/control/FieldControl.tsx:L83-86: 🟡 risk: `value={null}` is `isControlled` (L83) but `serializedValue` is `undefined` (L86), so `onChange` returns at L144 and the effect returns at L106. React treats `null` as uncontrolled, so typing changes the DOM with no dirty/filled/validation/`clearErrors` (all ran on main). Gate the L144 return on `serializedValue !== undefined`.`

`packages/react/src/field/control/FieldControl.tsx:L99-103: 🟡 risk: mount effect only ever sets `filled` true; the `valueProp === ''` → `setFilled(false)` branch is gone. A control swapped/remounted under the same `Field.Root` with an empty controlled value keeps stale `data-filled` (cleared on main). Add `else if (serializedValue === '') setFilled(false)`.`

`packages/react/src/field/control/FieldControl.tsx:L149-153: ❓ q: canceled uncontrolled change still runs `setDirty`/`setFilled` but skips `clearErrors`/`validation.change` → `data-dirty` next to a stale server error/validity; in the controlled path `details.cancel()` is ignored (L144 returns first, the value prop still validates). Body says cancel "stops the internal handling" — is this split intended? If not, check `details.isCanceled` right after L140.`

`packages/react/src/field/control/FieldControl.tsx:L111-114: ❓ q: programmatic reset to `''` on a `required` field validates with `markedDirtyRef` still true, so the `valueMissing` error shows right after the reset (`validationMode="onChange"`, or `onSubmit` after a submit attempt). Intended for the form-library-reset case the body cites?`

`packages/react/src/field/control/FieldControl.tsx:L158-160: ❓ q: body claims unmount/disable-while-focused no longer latches `data-focused`; nothing in the diff does that and `data-focused` still sticks in both cases. Dropped on purpose? Add the fix or trim the body.`

`packages/react/src/field/control/FieldControl.test.tsx:L47-80: 🔵 nit: render-count test runs default `onSubmit` mode, where `commit` bails before `setValidityData`, so it cannot catch the extra render. Add a `validationMode="onChange"` variant.`

`packages/react/src/field/control/FieldControl.test.tsx:L142-167: 🔵 nit: no coverage for the new controlled contract: rejected/rewritten value leaves field state untouched (the `FieldControl.tsx` L142-143 comment), programmatic change clearing `Form` errors, `details.cancel()` when controlled. Add one test each.`
