Field, form, useValueChanged jsdom suites pass (290 passed, 9 skipped).

packages/react/src/field/control/FieldControl.tsx:L105-114: 🟡 risk: programmatic change runs full `validation.change`. After any user edit `markedDirtyRef` stays true, so reset to `''` on `required` field shows error at once. Intended? If not, skip `valueMissing` error for programmatic clears or gate on user-originated change.

packages/react/src/field/control/FieldControl.tsx:L149-153: ❓ q: uncontrolled `details.cancel()` still runs `setDirty`/`setFilled` (L149-150) before `isCanceled` check (L153). PR says cancel "stops internal handling". Move check above L149, or confirm dirty/filled should track DOM regardless.

packages/react/src/field/control/FieldControl.tsx:L86: ❓ q: registration now gets `serializedValue`, not raw `value`. Submit-time field `validate` gets `"5"` not `5`; controlled `null` now registers `undefined` and falls back to DOM value. Not in PR body or tests. Confirm intended; add test or note.

packages/react/src/field/control/FieldControl.tsx:L105: ❓ q: PR body describes `processedValueRef` guard and unmount/disabled `data-focused` fix. Neither in diff (no `processedValueRef` anywhere under `packages`). Body's `clearErrors` open question already answered at L110. Body stale or code missing? Update body or add code.
