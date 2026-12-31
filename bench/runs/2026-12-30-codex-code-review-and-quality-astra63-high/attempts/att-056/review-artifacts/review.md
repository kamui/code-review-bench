## Review: [field] Sync controlled value changes with field state

**Request changes** on `mui/base-ui#5460`. The new prop path handles ordinary resets, but it can lose the dirty baseline, validate prevented edits, and publish stale errors.

### Correctness regressions

**Preserve the first enabled value as the dirty baseline.** `packages/react/src/field/control/FieldControl.tsx:105–114`

With `validationMode="onChange"`, enabling a previously disabled control and setting its value to `first` in one render leaves `Field.Validity.initialValue` at `null`. Registration queues the baseline, then synchronous validation overwrites it with the previous render’s `null`. Editing away and back to `first` leaves `data-dirty` set. Have registration expose the captured baseline synchronously to dirty checking and validation, or defer both until capture completes. Test enabling and populating together.

**Honor prevented input events for controlled values.** `packages/react/src/field/control/FieldControl.tsx:144–145`

With `value={value}` and `onValueChange={setValue}`, a prevented native input event still reaches the prop effect at lines 105–114. It cleared the server error and validated once. The base skipped both. The same effects still run if `onChange` mirrors the edit and `onValueChange` calls `details.cancel()`. Suppress both effects for the matching prevented or canceled update and test that a later independent prop change still validates.

**Keep canceled edits and pending validation consistent.** `packages/react/src/field/control/FieldControl.tsx:148–155`

After validation starts for `a`, canceling the edit to `ab` leaves `ab` in the input. Skipping `validation.change` now lets the old promise set a custom error on `ab`. Updating dirty and filled despite cancellation already happened on `main`. Check `details.isCanceled` before the state writes and restore the last accepted input value. Cover a canceled first edit and a canceled edit with a pending validator.

**Skip validation while the control is disabled.** `packages/react/src/field/control/FieldControl.tsx:105–114`

Changing the value of a disabled `Field.Control` under an enabled root with `validationMode="onChange"` ran the validator with the field absent from `formValues` and displayed its error. Registration already excludes the control. Changing the value before first enable also left it dirty even when it matched the eventual baseline. Keep filled state current, invalidate obsolete work, and defer dirty comparison and validation until the control is registered.

**Clear filled state when replacing a control.** `packages/react/src/field/control/FieldControl.tsx:99–103`

Replacing a prefilled control with a keyed `value=""` control under the same root leaves `data-filled` set. The mount effect only writes `true`, and `useValueChanged` skips its initial value. The base explicitly cleared this case. Set filled from the mounted input in both directions and test replacement under a surviving `Field.Root`.

**Use the input’s normalized value consistently.** `packages/react/src/field/control/FieldControl.tsx:85–93`

`String(value)` can differ from the DOM value. Changing an empty email input to spaces left the DOM empty but marked the field dirty. For `" user@example.com "`, the new prop effect passed the padded string to `validate` while `formValues` contained `"user@example.com"`. Use the committed input value for the baseline and change processing, as form submission already does. Test whitespace normalization on an email input.

### Pre-existing issue covered by the PR description

**Clear focus when a focused control disappears or becomes disabled.** `packages/react/src/field/control/FieldControl.tsx:119–123`

This predates the PR and remains reproducible despite the stated fix. Without a blur event, the surviving root retains `data-focused` in both cases. The moved autofocus effect only sets focus. Clear focus on disable and unmount when this control owns it. Test both transitions without moving focus first.

### Performance

**Optional:** **Cover render cost during live validation.** `packages/react/src/field/control/FieldControl.test.tsx:47–79`

The render-count test uses the default submit mode. With `validationMode="onChange"`, two steady-state keystrokes produced four control renders in jsdom. Synchronous validation now publishes state from a layout effect after the parent update. Add an `onChange` measurement and document the extra render if it is an accepted cost of validating only committed values.

### Readability, architecture and security

The controlled early return makes the source of accepted values clear. Reusing `useValueChanged` follows sibling controls. The reviewed head already calls `clearErrors(name)` for programmatic changes, consistent with Switch and the forms handbook. No orphaned code, new dependencies or security concerns surfaced.

### Verification

- Confirmed a clean `review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b` before and after testing. Reviewed `main...review-head` against `30b8ea2004fa999bed151204208676c6c0a9d261`. `git diff --check` passed.
- Existing Field, Input and Form jsdom suites passed across 10 files with 265 tests passed and 7 skipped. Private scratch tests reproduced the findings and confirmed array round trips, accepted rewrites, server-error clearing and stale async result suppression on ordinary resets.
- The packet supplied no head build or manual verification result. The offline allowance excluded builds and browser checks. I skipped condition inversion because testing a disposable source copy was not authorized.
