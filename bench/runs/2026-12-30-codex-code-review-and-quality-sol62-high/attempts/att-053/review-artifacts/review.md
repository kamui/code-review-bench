## Review: [field] Sync controlled value changes with field state

### Context

Reviewed `main...review-head` for mui/base-ui#5460. The head serializes controlled values and uses `useValueChanged` for accepted prop changes. It calls `clearErrors(name)` on that path. The packet’s proposed echo ref is absent.

### Verdict

**Request changes** — Controlled edits can erase server errors despite event prevention or a disabled field. Replacement controls and validation also have observable state and value regressions.

### Correctness

**Preserve prevented input when the parent echoes the value.** `packages/react/src/field/control/FieldControl.tsx:142–146`

The controlled return bypasses the event guard at line 153. With `value={value}` and `onValueChange={setValue}`, preventing the native input in capture still produced one validation call and removed the server error through lines 110–114. The base guarded both operations. The existing prevention test only exercises an uncontrolled input. Carry the prevented or canceled status through the corresponding controlled commit. Keep dirty and filled in sync, skip error clearing and validation for that echo, and test that a later programmatic change validates normally.

**Skip validation and error clearing for disabled controls.** `packages/react/src/field/control/FieldControl.tsx:110–114`

Changing a disabled field from `"abc"` to `"def"` under `validationMode="onChange"` called the validator and removed a stable Form server error. This new path bypasses the registration guard at line 95. Disabled fields are excluded from form validation and can still display external errors. Update filled independently and gate validation and error clearing on the control being enabled. Add a disabled rerender case to the existing server-error coverage.

**Clear filled state when an empty controlled input replaces a filled one.** `packages/react/src/field/control/FieldControl.tsx:99–105`

Swapping a keyed control from `value="abc"` to `value=""` leaves `data-filled` on the surviving root. The mount effect only sets true and `useValueChanged` starts with the new value, so it skips the reset. The base explicitly cleared filled for an empty controlled mount. Set filled in both directions on controlled mount and cover a keyed replacement under the same root.

**Use the committed input value for field state and validation.** `packages/react/src/field/control/FieldControl.tsx:111–114`

After a controlled number input changed from `"5"` to `"invalid"`, jsdom exposed an empty input while the new effect marked it filled and passed `"invalid"` to the validator. Form values read the DOM through `getValueFromInput`, so the validator and form can disagree about the same field. Read the committed DOM value in the change effect and use the same representation for the initial dirty baseline. Test a value that the input sanitizes to empty.

**Preserve the value type passed to explicit validation.** `packages/react/src/field/control/FieldControl.tsx:90–96`

With `value={5}`, `actionsRef.current.validate()` now passes `"5"` to the custom validator. On the base, `getRegistrationValue` in `useFieldControlRegistration` returned the registered number directly. Validators that compare against numeric values can now reject the same submission. Keep the raw value for explicit validation and normalize the dirty baseline separately. Cover the argument type in an imperative validation test.

**Consider:** **The focus cleanup described in the PR is still missing.** `packages/react/src/field/control/FieldControl.tsx:119–123`

This is pre-existing. Focusing the control and then unmounting it left `data-focused` on the surviving root in jsdom. The moved effect handles autofocus only, and blur is still the sole reset path. Clear focus when the focused control unmounts or becomes disabled and add lifecycle coverage.

### Readability & simplicity

The controlled early return clearly explains how rejected edits are handled. The tests describe observable behavior and count steady-state renders separately from the first change.

### Architecture

The change reuses the existing value-change hook and keeps synchronization local to Field.Control, which also backs Input. Registration serves both baseline capture and explicit validation. The type regression above shows where those responsibilities diverge. No orphaned code or new dependencies surfaced.

### Security

The change uses existing React input props and validation callbacks. I found no new injection, credential, or authorization exposure.

### Performance

The controlled render-count and single-validation tests passed. The packet’s benchmark alarms concern unrelated components on an earlier commit. Browser performance on this head remains unverified.

### Verification

- Verified a clean `review-head` at `14d39e5d1` against `main` at `30b8ea200` before testing and confirmed a clean checkout afterward. `git diff --check` passed.
- FieldControl, FieldRoot, Form and Input jsdom suites passed with 165 tests and 4 skips. Six private scratch assertions reproduced the six observations above. Base comparisons used source inspection.
- The execution policy permits scratch tests and lacks permission to test a disposable source copy, so I skipped condition inversion. Browsers were unavailable. The packet supplied no build or manual verification results, and I did not run a build.
