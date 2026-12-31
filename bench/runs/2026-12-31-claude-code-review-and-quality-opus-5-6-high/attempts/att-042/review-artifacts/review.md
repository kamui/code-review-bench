## Review: [field] Sync controlled value changes with field state (`mui/base-ui#5460`)

**Verdict: Request changes.** Syncing from the `value` prop is the right direction, and the numeric dirty-state fix works. However, the sync adds three regressions in ordinary controlled-input flows, and the description claims a focus fix that the code does not contain.

**Reviewed ref:** `review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`, against `main` at `30b8ea2004fa999bed151204208676c6c0a9d261`. `git status --short` was empty and `HEAD` matched the PR head before testing.

## Findings

### Required changes

#### 1.

**Clearing a controlled field after a successful submit now marks it invalid.** (`packages/react/src/field/control/FieldControl.tsx:105-115`)

The sync callback treats a programmatic reset like a user edit and calls `validation.change('')`. After any submit attempt, `submitAttemptedRef` and `markedDirtyRef` both stay `true`, so that call runs full validation and publishes `valueMissing`.

The trigger is a common pattern: a default-mode `<Form>`, a `required` controlled `Field.Control`, and `onFormSubmit={() => { save(); setValue(''); }}`. I ran it against both versions:

- Merge-base: the field stays `data-valid` and no error shows.
- Head: the submit succeeds, then the field becomes `data-invalid` and `Field.Error` shows "Constraints not satisfied".

Every required input in the form would do this at once. With `validationMode="onChange"`, a plain reset button does the same without a submit. The PR names "a form library reset" as a case it fixes, so this lands on its own target scenario. `Switch` already behaves this way on head, so this matches the siblings, but it is new for text inputs.

*Suggested fix:* Tell a programmatic change apart from the echo of a user edit (the `processedValueRef` in the PR description would do this). When a programmatic change returns the value to the baseline, cancel pending validation and publish a neutral validity state instead of validating. Add a submit-then-clear test with a `required` control. If matching the siblings is the intent, say so in the description, because users will see it.

#### 2.

**A field that is disabled while its value loads becomes dirty, and can lose its baseline for good.** (`packages/react/src/field/control/FieldControl.tsx:105-115`)

A disabled control is not registered, so `validityData.initialValue` is still `null` when the sync callback compares against it. Take `<Field.Control disabled={!data} value={data?.name ?? ''} />`, where the value loads as `'John'` and the control is enabled in the same commit:

- Merge-base: the field is filled and pristine.
- Head: the field is `data-dirty` before the user touches it. It is also dirty if it loads first and is enabled later.

In `validationMode="onChange"` the damage is permanent. Registration queues `initialValue: 'John'`. Then `validation.change` calls `commit`, which writes back the stale `initialValue: null` from its closure (`useFieldValidation.ts:307`). The baseline is only captured once, so it never recovers. In my probe, editing to `John2` and back to `John` stayed dirty, while clearing the field to `''` read as pristine.

The stale write in `commit` is pre-existing, and `Switch` also reports dirty in the same-commit case. This change is what exposes `Field.Control` to both.

*Suggested fix:* Do not run the dirty and validation sync for a change that happened while the control was disabled, or in the commit that first registers it; update only `filled` there. Separately, have `commit` preserve the current baseline with a functional update (`setValidityData((prev) => ({ ...next, initialValue: prev.initialValue }))`). Add a test for the load-then-enable case.

#### 3.

**`data-filled` stays set when a controlled control remounts empty.** (`packages/react/src/field/control/FieldControl.tsx:99-103`)

The old effect called `setFilled(false)` when a controlled value was `''`. The replacement only ever sets `true`, and `useValueChanged` does not fire on mount. If a filled control is hidden, its value is reset to `''`, and it is shown again inside the same `Field.Root`, nothing clears the flag.

Probe result after hide, reset and show: the input is empty on both versions, but head reports `data-filled` and the merge-base does not. Floating labels styled from `data-filled` would sit in the wrong position over an empty input. The new "does not set filled state on mount" test passes because it only covers a fresh `Field.Root`.

*Suggested fix:* Restore the false branch on mount for controlled values, for example `else if (isControlled) { setFilled(false); }`, and add a remount test beside the existing "keeps the original baseline when a controlled control remounts" case.

#### 4.

**The description promises a focus fix that is not in the diff, and describes a different implementation.** (`packages/react/src/field/control/FieldControl.tsx:119-123`)

The PR body says a control that unmounts or becomes disabled while focused "no longer latches `data-focused`". The focus effect was only moved, not changed. On head, `data-focused` remains set after both disabling and unmounting a focused control, exactly as on the merge-base. The latch itself is pre-existing; the problem here is the claim that it is fixed.

Two other statements are also wrong for this commit:

- `processedValueRef` does not exist. Controlled changes return early from `onChange` instead.
- The open question says this PR does not call `clearErrors(name)` on a value change. Line 110 does, and a programmatic change cleared a server error in my probe.

The commit message has no body, so the PR description is the only record of intent.

*Suggested fix:* Either add the focus cleanup with tests for disable and unmount, or remove the claim and track it separately. Update the `processedValueRef` and `clearErrors` paragraphs to match the code.

### Optional

#### 5.

**Optional:** **`details.cancel()` and a prevented native event only stop part of the internal handling.** (`packages/react/src/field/control/FieldControl.tsx:138-156`)

The description says `cancel()` now stops the internal handling. In practice:

- **Uncontrolled:** validation is skipped, but `setDirty` and `setFilled` still run. That is reasonable because the DOM keeps the typed text, but it is not what the description says.
- **Controlled:** the early return bypasses the guard. If the consumer cancels or the native event is prevented, but the value still updates, the sync validates and clears server errors. For a prevented event this is a change: the merge-base kept the server error and did not validate; head clears it and validates once.

The second case is rare, and "the prop is the source of truth" is a defensible rule.

*Suggested fix:* State the intended contract in the code comment and description, and assert dirty and filled in the cancel test. If the prevented-event workaround should still cover controlled inputs, carry that decision into the sync.

#### 6.

**Optional:** **The "renders once per keystroke" test misses the mode where the render count doubles.** (`packages/react/src/field/control/FieldControl.test.tsx:47-80`)

The test uses the default `onSubmit` mode, where `validation.change` returns early on a valid field. With `validationMode="onChange"`, validation now runs in a layout effect after the value commit, so its `setValidityData` causes a second synchronous render. Three steady-state keystrokes rendered the control 3 times on the merge-base and 6 times on head. The same path applies in the default mode after a submit attempt.

Sibling controls already pay this cost, so I would not block on it, but the test's comment ("must not schedule a second render per keystroke") does not hold in general.

*Suggested fix:* Narrow the test name and comment to the default mode, or add an `onChange` case that records the expected count.

#### 7.

**Optional:** **Some of the new contract has no test.** (`packages/react/src/field/control/FieldControl.test.tsx:97-201`)

From reading the tests, these behaviors could regress unnoticed:

- A value the consumer rejects or rewrites never reaches field state. This is the reason given for the early return at `FieldControl.tsx:142-146`.
- A programmatic change clears a server error through `clearErrors(name)`. Every new controlled test renders without a `Form`.
- A programmatic change cancels a pending async or debounced validation, which the description lists as a motivating bug.

Both of the first two worked in my probes; I did not probe the third.

*Suggested fix:* Add one test for each: a rejecting `onValueChange` with a server error present, a programmatic change inside `<Form errors>`, and a stale async validator that resolves after a reset.

### FYI

#### 8.

**FYI** **`validate` now receives a string on submit for non-string controlled values.** (`packages/react/src/field/control/FieldControl.tsx:85-97`)

Registration passes `serializedValue`, so with `value={5}` a submit-time `validate` gets `'5'`, where the merge-base passed the number `5`. This makes submit consistent with change and blur, which always passed the DOM string, so it is an improvement. It can still break a validator that checks `typeof value === 'number'`, so it deserves a line in the description or changelog.

## Five-axis summary

- **Correctness:** Findings 1-3 are regressions, each reproduced on head and absent on the merge-base. Numeric dirty state, single validation per keystroke, and rejected values work as intended.
- **Readability:** The early return for controlled inputs is easy to follow and its comment explains why. No dead code found.
- **Architecture:** Using `useValueChanged` matches the sibling controls and is better than a bespoke guard. It also brings over the siblings' reset and disabled-field behavior.
- **Security:** No concerns. No new input sinks, dependencies or secrets.
- **Performance:** One extra render per keystroke when validating on change (finding 6). The CI benchmark alarms are for menu, dialog and tooltip mounts at commit `6a40cf1`, not this head, so they say nothing about this change.

## Verification

- **Existing tests:** the field, fieldset, form and input suites pass in jsdom on head: 303 passed, 9 skipped, 12 files.
- **Head and merge-base comparison:** I ran scratch tests from the private work directory, using the clone's head source and a scratch copy of the merge-base `FieldControl.tsx`. Results quoted above come from those runs.
- **Condition inversion:** not performed, because the task does not explicitly permit mutating a disposable copy. Test gaps in finding 7 come from reading, not mutation results.
- **Not run:** Chromium tests, type checking, lint, build and visual checks. The packet's CI comments are for the earlier commit `6a40cf1`.
- **Clone:** unchanged after the review; the working tree is clean and the tree identity is the same.

## Checklist

- [x] Context understood
- [ ] Change matches its description (finding 4)
- [ ] Edge cases handled (findings 1-3)
- [ ] Tests cover the change adequately (findings 6-7)
- [x] Follows existing patterns, with no unnecessary complexity
- [x] No security concerns
- [x] Existing jsdom tests pass
- [ ] Build verified (not run)

**Merge recommendation: Request changes.** Resolve findings 1-4, or explicitly accept finding 1 as intended sibling parity, before merging.
