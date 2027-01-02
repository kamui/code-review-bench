## Review: [field] Sync controlled value changes with field state (mui/base-ui#5460)

**Verdict: Request changes.** The numeric dirty fix works and the approach follows the sibling controls, but the new prop-driven path introduces two regressions for controlled inputs (findings 1 and 2), `details.cancel()` is half-applied (finding 4), and the PR description does not match the code (finding 3).

Reviewed ref: `review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`, range `main...review-head` (merge-base `30b8ea2004fa999bed151204208676c6c0a9d261`). `git status --short` was empty and `HEAD` matched the PR head before and after every run.

### Context
- [x] I understand what this change does and why

`Field.Control` now registers the stringified controlled value, and syncs dirty, filled, form errors and validation from the `value` prop through `useValueChanged`, as Switch, Checkbox and the others do. For controlled controls the `onChange` handler now only calls `onValueChange`; uncontrolled controls keep the handler path, with a new `details.isCanceled` check. 2 files, +197 / −26.

### Findings

Findings 1, 2 and 4 are regressions introduced by this change. Finding 3 is about the description. Pre-existing problems are listed separately below.

**1. `packages/react/src/field/control/FieldControl.tsx:105-115` — regression: clearing a controlled value from code now shows a required error on a form the user just submitted.**

The new prop-sync path runs the full `validation.change()` for every controlled value change, including ones the user did not type.

Probe on the head: `<Form onFormSubmit={() => setValue('')}>` around `<Field.Control required value={value} onValueChange={setValue} />` with `<Field.Error match="valueMissing">`. Type `milk`, submit. The submit succeeds with `{ todo: 'milk' }`, the handler clears the value, and the now-empty input has `aria-invalid="true"`, the root has `data-invalid`, and the error is rendered.

On `main` the only caller of `validation.change` was the `onChange` handler, so the same reset left the field valid. It happens in the default Form mode: `submitAttemptedRef` stays `true` after a successful submit (`form/Form.tsx:112`) and `markedDirtyRef` is never reset (`field/root/FieldRoot.tsx:74-76`). Both are pre-existing, and this change is what makes them reachable from a reset.

Suggested fix: on the prop-driven path, do not publish new errors for a value the user did not enter. Clear stale errors and invalidate pending async results, but use the `revalidate` form of `commit` (or skip it) when the change did not come from the `onChange` handler. If parity with Switch and Checkbox is intended instead, pin submit-then-clear with a test and call it out in the changelog.

**2. `packages/react/src/field/control/FieldControl.tsx:144-146` (with `:105-115`) — regression: a controlled keystroke renders twice whenever change-validation publishes.**

User edits on a controlled control are no longer handled in the event handler, where they were batched with the consumer's `setState`. They are handled in a layout effect after the value prop echoes back, and `setValidityData` there forces a second synchronous render pass.

Measured on the head with `validationMode="onChange"` and `validate={() => null}`: 4 renders of the control for 2 keystrokes when controlled, 2 when uncontrolled. On `main` the controlled case was one batched render per keystroke. This applies to `onChange` mode and to the default `onSubmit` mode after the first submit attempt.

The new test at `FieldControl.test.tsx:47-80` says "The controlled echo must not schedule a second render per keystroke", but it runs in the default mode with no submit attempt, where `commit` returns before publishing. It cannot see this.

Suggested fix: handle user edits in `onChange` and make the prop path skip the value it just handled (the `processedValueRef` guard the PR body describes but the diff does not contain), keeping the effect for programmatic changes only. Otherwise accept the cost and extend the render-count test to `validationMode="onChange"` so the number is pinned either way.

**3. PR description — it does not describe the code at `14d39e5d1`; correct it, or push the missing code, before merge.**

- `processedValueRef` is described as the guard against validating a keystroke twice. It does not exist anywhere in the repository. The diff uses an early `return` for controlled values at `FieldControl.tsx:144-146` instead.
- "A control that unmounts or becomes disabled while focused no longer latches `data-focused`": the diff only moves the existing `autoFocus` effect. There is no focus change and no test for one.
- The open question says this PR does not call `clearErrors(name)` on a programmatic change. It does, at `FieldControl.tsx:110`. A probe with a stable `errors` object shows the server error removed after a button-driven `setValue`.
- "`details.cancel()` in `onValueChange` now stops the internal handling" is only partly true; see finding 4.

This text becomes the commit history, and the open question asks reviewers to decide something the code has already decided.

**4. `packages/react/src/field/control/FieldControl.tsx:148-156` — regression: `details.cancel()` is half-applied and leaves field state out of step with the input.**

For an uncontrolled control, `setDirty` and `setFilled` run before the `isCanceled` check; only `clearErrors` and `validation.change` are skipped. Nothing reverts the native input, so its value still changes.

Probe: `required`, `defaultValue="x"`, `validationMode="onChange"`, `onValueChange` calls `details.cancel()`; clear the input. Result: DOM value `""`, `data-dirty` set, `data-filled` removed, native `validity.valueMissing === true`, but no error and no `aria-invalid`. On `main` the same interaction validated and showed the error.

For a controlled control the flag is never read, because `:144` returns first. The new test at `FieldControl.test.tsx:189-201` pins the half-state.

Suggested fix: pick one meaning. Either cancel skips all four updates (move the check above `setDirty`) and the docs say an uncontrolled input's DOM value still changes, or keep ignoring cancel for this component as before.

**5. Consider: `packages/react/src/field/control/FieldControl.tsx:111-114` — a value loaded after mount now marks the field dirty and validates immediately.**

Probe: `value=""` on first render, `setValue('not-an-email')` in an effect, `validationMode="onChange"`. The root gets `data-dirty` and `data-invalid`, and the error text shows before any interaction. On `main` a prop change only updated `filled`.

This matches how Switch, Checkbox and Select already behave, and the baseline comment in `internals/field-register-control/useFieldControlRegistration.ts:85-90` (re-key `Field.Root` for a new baseline). It may be the intended contract, but edit forms that hydrate text inputs are common and this is a visible change for them. Worth a changelog line and a test that pins it.

**6. Consider: `packages/react/src/field/control/FieldControl.test.tsx` — three behaviours the change adds have no test.** (By reading only; the condition-inversion experiment was not run, see Verification.)

- `clearErrors(name)` on the controlled path (`FieldControl.tsx:110`): no test under `field/`, `form/` or `input/` combines a controlled text control with `<Form errors>`, so deleting that line should leave the suite green. Missing case: a controlled control under `<Form errors={stableObject}>`, changed by typing and by a button, asserting the error is removed.
- The comment at `FieldControl.tsx:142-143` ("a value the consumer rejects or rewrites never reaches the field state"): no test has `onValueChange` decline to update state and asserts dirty, filled and `validate` are untouched.
- The description's async claim (a pending validator for the old value must not publish after a programmatic change) has no test.

**7. Optional: `packages/react/src/field/control/FieldControl.tsx:110-114` and `:149-155` — the same four-step sync (clear errors, dirty, filled, validate) now exists twice with different guards.**

Extract one local `syncFieldState(nextValue)` and call it from both paths, so the cancel and prevented-event guards and the ordering note (`validation.change` reads `markedDirtyRef`) live in one place. The `// Workaround for …/9023` comment at `:152` also now labels a condition that includes the unrelated cancel check.

**8. FYI: `packages/react/src/field/control/FieldControl.tsx:86-97` — `validate` now receives a string on submit for non-string controlled values.**

With `value={5}`, form submit and `actionsRef.validate()` passed the number `5` to `Field.Root`'s `validate` on `main`. On the head it is `"5"` (probe confirmed), and `validityData.initialValue` is a string too. This is consistent with what change and blur validation always passed, and it is what fixes the dirty bug. Worth a changelog mention.

### Pre-existing (not introduced by this change)

- **FYI:** `packages/react/src/form/Form.tsx:112` never resets `submitAttemptedRef` after a successful submit, and `setDirty(false)` in `packages/react/src/field/root/FieldRoot.tsx:69-78` never resets `markedDirtyRef`. Both exist on `main`; they are what turns a programmatic reset into a required error in finding 1.
- **FYI:** `packages/react/src/form/Form.tsx:75-77` re-applies `errors` whenever the prop's identity changes, so an inline `errors={{ … }}` object brings a cleared error back on the owner's next render. Seen in a probe; unchanged by this PR.

### Correctness
- [x] Change matches spec/task requirements — the two headline bugs are fixed (numeric dirty baseline; programmatic changes sync filled, dirty and validity)
- [ ] Edge cases handled — programmatic reset after submit (1), cancel (4), hydration (5)
- [x] Error paths handled — server errors arriving in the same commit as a new value survive (probe)
- [ ] Tests cover the change adequately — see 2 and 6

### Readability
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [ ] No unnecessary complexity — the sync sequence is duplicated across two paths (7)

### Architecture
- [x] Follows existing patterns — same `useValueChanged` shape as `SwitchRoot.tsx:105-111`
- [x] No unnecessary coupling or dependencies — no new dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it — not a refactor
- [x] No feature logic in shared modules; file stays within a healthy size — 207 and 273 lines

### Security
- [x] No secrets in code
- [x] Input validated at boundaries — not applicable; no new input surface
- [x] No injection vulnerabilities
- [x] Auth checks in place — not applicable
- [x] External data sources treated as untrusted — not applicable

### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints — not applicable
- [ ] No unnecessary re-renders — controlled keystrokes render twice when validation publishes (2)

### Verification
- [x] Tests pass — on the head, jsdom: `FieldControl.test.tsx` 26 passed, 1 skipped (browser-only); the `field`, `form` and `input` path selection (12 files, which also matched `fieldset`) 303 passed, 9 skipped
- [ ] Build succeeds — not run; no build, typecheck or lint was run
- [ ] Manual verification done — no browser available, so the chromium test mode and anything judged from rendered output were not checked

What I ran beyond the suite: eleven scratch probes from the private work directory against the head sources, which produced the observations quoted in findings 1, 2, 3, 4, 5 and 8. Statements about `main` come from reading the base code, not from running it.

Condition-inversion experiment: **not run.** The clone is read-only and the task does not explicitly permit testing a mutated disposable copy, so "would the tests catch a regression" was answered by reading only (finding 6).

Author's verification story: the description names no test runs or manual checks. The bot comments in the packet (bundle size +276 B, benchmark alarms on Menu, Dialog and Tooltip) are for commit `6a40cf1`, not the head SHA, and this diff touches only `Field.Control`, so I did not rely on them.

Dead code: none identified.

### Verdict
- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

Required before merge: findings 1, 2, 3 and 4. Findings 5 to 8 are optional or informational.
