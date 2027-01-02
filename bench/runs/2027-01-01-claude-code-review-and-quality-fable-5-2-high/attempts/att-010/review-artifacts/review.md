## Review: [field] Sync controlled value changes with field state (mui/base-ui#5460)

**Verdict: Request changes.** The code change is sound and fixes the two bugs it targets, but the description no longer matches the head (one claimed fix is absent, one stated non-behaviour is present and untested), and the rewrite of the mount effect drops a reset that `main` had. All three required items are small.

**Reviewed ref:** `review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`, range `main...review-head` (merge-base `30b8ea2004fa999bed151204208676c6c0a9d261`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after every run. Nothing in the clone was changed.

### Context

`Field.Control` now registers the string form of a controlled `value`, and syncs dirty, filled, form errors and validation from the `value` prop through `useValueChanged`, as the sibling controls do. For a controlled control the change handler only calls `onValueChange`; for an uncontrolled one it keeps the old handler path and additionally honours `details.cancel()`. 2 files, +197 / −26.

What holds up, checked on the head:

- A numeric `value={5}` clears `data-dirty` when the user returns to `5` (the PR's own test).
- A programmatic change updates filled and dirty and validates once.
- A pending async validator for the old value is discarded after a programmatic clear (probe).
- A user change validates once, not twice, when controlled (the PR's own test, in strict mode).
- The rewritten render-count test counts real `Field.Control` renders; the old wrapper component never re-rendered, so it measured nothing.

### Findings

Ordered by leverage. Each is labelled as a regression from this change, a pre-existing defect, or a description problem.

**1. `packages/react/src/field/control/FieldControl.tsx:110` — The controlled sync path clears form errors, which the description says this PR does not do, and nothing tests it. (Required; description/code mismatch)**

The PR body's open question states: "The sibling controls also call `clearErrors(name)` when their value changes. This PR does not." The head does call it, at line 110 inside the new `useValueChanged` callback. Probe on the head: a controlled `Field.Control` inside `<Form errors={ERRORS}>` (stable object) lost its "Server error" text both when a button called `setValue('y')` and when the user typed. No test in the diff, or in the field, form and input suites, asserts this for a controlled control; the only errors test (`FieldControl.test.tsx:203`) is uncontrolled and covers the prevented case. The body also describes a `processedValueRef` echo guard that does not exist at this head; the echo is avoided by the early return at lines 144-146 instead.

**Why it matters:** The one behaviour the author left open was decided in code without a record, and by reading, line 110 can be deleted with every test still green. The description becomes the squash commit message, so history would say the opposite of what shipped.

**Suggested fix:** Keep line 110 (it matches `SwitchRoot.tsx:105-111` and the other siblings), add a test that a programmatic and a typed controlled change each clear a `Form` error (use a stable `errors` object: an inline literal is restored by `Form`'s own `useValueChanged(externalErrors)` when the parent re-renders), and rewrite the body to drop the open question and the `processedValueRef` paragraph.

**2. `packages/react/src/field/control/FieldControl.tsx:158-164` — The `data-focused` latch fix the description lists is not in the diff. (Required; pre-existing defect, not a regression)**

The body says "A control that unmounts or becomes disabled while focused no longer latches `data-focused`". The only focus code the diff touches is the `autoFocus` effect, moved unchanged to lines 119-123; `onFocus`/`onBlur` at 158-164 are as on `main`. Probe on the head: focus the control, then set `disabled` → `Field.Root` keeps `data-focused`; focus the control, then unmount it → `Field.Root` keeps `data-focused`. The defect exists on `main` too, so this change does not cause it, but it does not fix it either.

**Why it matters:** The commit message would record a fix that did not ship, and anyone reading the changelog would consider the bug closed.

**Suggested fix:** Remove the bullet from the description, or add the fix with tests: call `setFocused(false)` from an effect cleanup on unmount and when `disabled` becomes true. Given the change-sizing guidance, a separate small PR is the cleaner home for it.

**3. `packages/react/src/field/control/FieldControl.tsx:99-103` — A controlled control that mounts with an empty value no longer resets `filled`. (Required; regression, narrow)**

On `main` the effect also had `else if (hasExternalValue && valueProp === '') { setFilled(false); }`, and it ran on the mount of every control instance. The head's mount effect only ever sets `true`, and a fresh instance's `useValueChanged` ref starts at the current value, so nothing corrects a stale `filled` held by `Field.Root`. Probe on the head: `<Field.Control key={k} value={value} />` with a reset that does `setValue(''); setK(k + 1)` leaves `data-filled` on `Field.Root` while the input is empty; hiding the control, emptying the value and showing it again does the same. It stays wrong until the next edit. The base behaviour is from reading `main`, not from running it.

**Why it matters:** `data-filled` drives floating-label styling, so a reset form shows a label floating over an empty input. The pattern (keying or conditionally rendering a control and clearing its value) is uncommon, which is why this is narrow, but it is a behaviour `main` had.

**Suggested fix:** Make the mount effect authoritative in both directions, for example `setFilled(Boolean(validation.inputRef.current?.value))`, and add a remount test next to `FieldControl.test.tsx:179`.

**4. `packages/react/src/field/control/FieldControl.tsx:105-115` — Consider: controlled keystrokes now cost two render passes whenever validation runs on change. (Regression; performance)**

On `main`, dirty, filled, `clearErrors` and `validation.change` all ran inside the change handler and were batched with the consumer's `setState`: one render. On the head the value renders first, then the layout effect calls `validation.change`, and `commit` publishes a new object through `setValidityData` (`useFieldValidation.ts:313`), forcing a second synchronous render of the `Field.Root` subtree. Measured on the head with `validationMode="onChange"` and `validate={() => null}`: 4 control renders for 2 keystrokes when controlled, 2 when uncontrolled (the uncontrolled path is still the handler path `main` used for both). The same applies in the default `onSubmit` mode after a submit attempt. The new test at `FieldControl.test.tsx:47-80` passes only because, in the default mode before submit, `commit` returns early (`useFieldValidation.ts:169-172`); its comment "The controlled echo must not schedule a second render per keystroke" is true for that mode only.

**Why it matters:** Text inputs are the highest-frequency control, and validate-on-change forms are where per-keystroke cost shows. The test reads as a general guarantee that the code does not give.

**Suggested fix:** If the cost is accepted (the sibling controls pay it too), narrow the test name and comment to the mode it covers and add an `onChange`-mode case that pins the real count. If it is not, have `commit` skip `setValidityData` when the next validity data equals the current one, which helps every control built on `useValueChanged`.

**5. `packages/react/src/field/control/FieldControl.tsx:148-156` — Consider: `details.cancel()` is half-applied when uncontrolled and ignored when controlled. (New behaviour)**

For an uncontrolled control, lines 149-150 update dirty and filled before the new `!details.isCanceled` check, which then skips `clearErrors` and `validation.change`. The DOM value cannot be reverted, so the field's validity now describes a value that is no longer in the input. Probe on the head (`validationMode="onChange"`, `validate` rejects `'a'`): type `a` → error shown; cancel the next change and type `valid value` → the input shows `valid value`, the error and `data-invalid` remain, `validate` is not called again, and dirty/filled did update. On `main` the cancel was ignored and validity stayed accurate. For a controlled control `isCanceled` is never read: cancelling and still calling `setValue` validates as usual. Neither matches the body's "now stops the internal handling".

**Why it matters:** A consumer calling `cancel()` on an uncontrolled input gets a stale error until blur or submit, which is the kind of staleness this PR sets out to remove.

**Suggested fix:** Pick one meaning. Either treat cancel as having no effect on a native uncontrolled input (drop `&& !details.isCanceled`), or skip the whole block including dirty and filled and document that cancel is only meaningful when controlled. Extend the test at `FieldControl.test.tsx:189` to pin dirty and filled either way.

**6. `packages/react/src/field/control/FieldControl.test.tsx:142-167` — Optional: the description's headline scenarios have no test.**

The programmatic test only covers `''` → `'external'`. Not covered: a clear or reset (`value` → `''`) removing `data-filled`, `data-dirty` and a visible error; a pending async validator for the old value being discarded (a probe shows the head does discard it); the `serializedValue === undefined` guard at `FieldControl.tsx:106-108`; and a consumer rejecting or rewriting a value, which is the reason the comment at lines 142-143 gives for the early return.

**Why it matters:** These are the cases the PR body uses to justify the change, and the mutation experiment could not be run here, so reading is the only evidence that a regression in them would be caught.

**Suggested fix:** Add one test per scenario; each is a few lines with the existing `App` pattern.

**7. `packages/react/src/field/control/FieldControl.tsx:144-146` — FYI: the `defaultPrevented` guard no longer applies to controlled controls.**

On `main` a prevented native event skipped `clearErrors` and validation in both modes. On the head the controlled path returns before that check and syncs from the prop, so a prevented `input` event whose value the consumer still commits validates once and clears the form error (probe on the head, stable `errors` object). That is consistent with the prop-driven design; the existing test at `FieldControl.test.tsx:203` now covers the uncontrolled case only.

**Why it matters:** It is a silent behaviour change on a path with a named workaround comment.

**Suggested fix:** None required. Add a controlled variant of the test at line 203 if the workaround is still meant to hold there.

**8. `packages/react/src/field/control/FieldControl.tsx:105-115` — FYI: user-visible behaviour changes worth a changelog line.**

By design, and matching the sibling controls: populating a controlled input from code (for example async-loaded data, `''` → `'bad'`) now sets `data-dirty` and, in `onChange` mode, validates and shows the error with `data-touched` still absent; resetting a `required` field to `''` after the user has typed shows the required error at once while `data-dirty` is cleared, because `markedDirtyRef` latches (`FieldRoot.tsx:74-76`). Separately, because line 93 registers the serialized value, `validate` now receives `"5"` rather than `5` for `value={5}` on `actionsRef.validate()` and submit, which agrees with what the change path always passed.

**Why it matters:** Apps that load or reset controlled text inputs will see dirty state and on-change errors where `main` showed none.

**Suggested fix:** None in code. Mention it in the release notes; re-keying `Field.Root` remains the way to take a fresh baseline.

### Five-axis summary

- **Correctness:** the two targeted bugs are fixed. One narrow regression (finding 3), one new half-applied behaviour (finding 5), and two description claims that do not match the code (findings 1 and 2).
- **Readability:** clear. The comments at lines 85 and 142-143 explain the non-obvious choices. No dead code or unused imports were left behind.
- **Architecture:** follows the existing `useValueChanged` pattern used by Switch, Checkbox, OTP Field and the rest, and reuses the canonical helper. `FieldControl.tsx` is 207 lines and the test file 273, both well inside a healthy size.
- **Security:** nothing relevant. The only new data handling is `String(value)` on a prop; no new sinks, inputs or dependencies.
- **Performance:** one extra render pass per controlled keystroke when validation runs on change (finding 4). The +17% bench alarms in the packet are on Menu, Dialog and Tooltip mounts, which this two-file diff does not touch, so I treat them as noise.

### Tests and verification

- **Existing suite, head:** `FieldControl.test.tsx` — 26 passed, 1 skipped (the SSR autofocus test, which is browser-only). The field, fieldset, form and input suites together — 12 files, 303 passed, 9 skipped.
- **Scratch probes, head:** 20 probes run from the private work directory against the clone's sources; the results are quoted in the findings. Statements about `main` come from reading `main`'s source, not from running it.
- **Condition inversion not performed.** The skill asks for one added condition to be inverted and the suite re-run. That needs a modified copy of the source, the clone is read-only, and the task does not explicitly permit testing a disposable copy, so it was skipped. By reading instead: the early return at lines 144-146 is guarded by the "validates once when a controlled value…" test, and `!details.isCanceled` by the cancel test; `clearErrors(name)` at line 110 and the `undefined` guard at lines 106-108 are guarded by nothing.
- **Author's verification story:** the bot comments in the packet (bundle size, benchmarks, deploy preview) are for commit `6a40cf1`, not the head `14d39e5d1`, so there is no CI evidence for the reviewed commit. That also fits the description having been written for an earlier revision.
- **Not run:** the chromium test mode, build, type check and lint (outside the allowance or unavailable).

### Dead code

None identified. Nothing became unreachable or unused.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [ ] Change matches spec/task requirements — description and code disagree (findings 1, 2, 5)
- [ ] Edge cases handled — remount with an empty value (finding 3)
- [x] Error paths handled
- [ ] Tests cover the change adequately — findings 1 and 6

#### Readability
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [x] No unnecessary complexity

#### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size

#### Security
- [x] No secrets in code
- [x] Input validated at boundaries
- [x] No injection vulnerabilities
- [x] Auth checks in place (not applicable)
- [x] External data sources treated as untrusted (not applicable)

#### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

#### Verification
- [x] Tests pass — on the head, jsdom only
- [ ] Build succeeds — not run
- [ ] Manual verification done — not possible here (no browser)

#### Verdict
- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

**Merge recommendation:** do not merge as is. Merge once the description matches the code (findings 1 and 2), the controlled `clearErrors` path has a test (finding 1), and the mount effect resets `filled` (finding 3). Findings 4 to 8 are for the author's judgement and do not block.
