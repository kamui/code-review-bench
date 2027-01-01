Checked with scratch probes against a `main` copy of `FieldControl`; PR test file passes (26 passed, 1 skipped).

`packages/react/src/field/control/FieldControl.tsx:L114`: 🟡 risk: programmatic reset now runs full validation. Controlled `required` input in default `onSubmit` mode: type, submit, `onFormSubmit` → `setValue('')` leaves the freshly reset field `data-invalid` with the valueMissing error (`submitAttemptedRef` and `markedDirtyRef` stay true); on `main` it came back clean. Record the user-handled value in `onChange` (the `processedValueRef` the PR body describes) and for a non-user change back to `initialValue` reset validity instead of calling `validation.change`; add a submit-then-reset test.

`packages/react/src/field/control/FieldControl.tsx:L144-146`: 🟡 risk: early return skips the `defaultPrevented` guard (L153) for controlled inputs. Prevented native `input` + parent echo → L110/L114 clear the `Form` error and call `validate`; `main` did neither. Test at `FieldControl.test.tsx:L203` covers uncontrolled only. Flag prevented/canceled events in a ref inside `onChange` and skip the prop sync for that echo; add the controlled variant of that test.

`packages/react/src/field/control/FieldControl.tsx:L149-153`: 🟡 risk: `details.cancel()` half-applied. Uncontrolled: `clearErrors`/`validation.change` skipped but L149-150 still flip dirty/filled and the DOM keeps the typed text, so validity is stale vs the real value. Controlled: L144 returns before `isCanceled` is read, so cancel is ignored when the parent still sets the value. Move L149-150 under the L153 guard or keep validating (a native input cannot be un-typed); honor `isCanceled` in the controlled path and test it.

`packages/react/src/field/control/FieldControl.tsx:L105-115`: 🟡 risk: no `disabled` guard. Programmatic change on a control-level `disabled` input (computed/read-only field) now calls `validate` and sets `data-dirty`/`data-invalid` on the root; the DOM change path never could. Skip `validation.change` while `disabled`.

`packages/react/src/field/control/FieldControl.tsx:L105-115`: 🟡 risk: sync moved into a layout effect → controlled + `validationMode="onChange"` renders twice per keystroke (4 vs 2 on `main` for 2 keystrokes; `commit` always calls `setValidityData` with a new object). Test at `FieldControl.test.tsx:L47-80` asserts one render but only in default mode. Keep user edits in the `onChange` batch and dedupe the prop echo, or extend that test to `onChange` mode and accept the cost explicitly.

`packages/react/src/field/control/FieldControl.tsx:L110`: ❓ q: PR body says programmatic changes do not call `clearErrors(name)` (its open question); this line does, so a programmatic change now clears the `Form` error. Which is intended? No test either way.

`packages/react/src/field/control/FieldControl.tsx:L158-164`: ❓ q: PR body claims unmount/disable-while-focused no longer latches `data-focused`, and a `processedValueRef` echo guard. Neither is in the diff; disabling a focused control still leaves `data-focused` on the root. Missing commit or stale body?

`packages/react/src/field/control/FieldControl.tsx:L111`: ❓ q: async-loaded value (`''` → fetched) now sets `data-dirty` (baseline captured once at mount) and validates in `onChange` mode with no user input. Intended for load / `reset(values)` flows?
