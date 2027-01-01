packages/react/src/field/control/FieldControl.tsx:L106: 🟡 risk: controlled `value={null}` hits early return at L106 (`serializedValue === undefined`). Clear-to-null skips `setDirty`/`setFilled`/`clearErrors`/`validation.change`, so dirty, filled, and error state stay stale. Sync `null` as `''`; skip only when uncontrolled.

packages/react/src/field/control/FieldControl.tsx:L142: ❓ q: PR body says `processedValueRef` guards the prop echo, `details.cancel()` stops controlled handling, and unmount/disabled focus latch is fixed. None of these are in the diff: no `processedValueRef`, cancel only checked at L153 (uncontrolled path), no focus cleanup change. Which is intended?

packages/react/src/field/control/FieldControl.tsx:L110: ❓ q: PR body says this PR does not call `clearErrors(name)` on programmatic change, but L110 does. Which behavior ships? Code appears to answer the body's open question.
