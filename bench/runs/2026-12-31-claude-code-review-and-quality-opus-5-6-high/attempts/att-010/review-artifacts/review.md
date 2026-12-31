# Review: `mui/base-ui#5460` — [field] Sync controlled value changes with field state

**Verdict: Request changes.** Syncing `Field.Control` from its `value` prop is the right direction and matches the sibling controls, and the numeric dirty-state fix works. However, the new path erases blur validation results when a consumer formats the value on blur, and the description claims a focus fix that the diff does not contain.

Reviewed `main...review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b` (merge-base `30b8ea200`). The checkout was clean and on that commit before and after testing.

## Required changes

**1. Formatting the value on blur wipes the validation error (regression)** — `packages/react/src/field/control/FieldControl.tsx:105-115`

With `validationMode="onBlur"`, a consumer that trims or formats the value in `onBlur` now loses the result of the blur validation. The blur handler commits the raw value, then the reformatted `value` prop reaches `useValueChanged`, which calls `validation.change()`. Outside on-change validation, that runs `commit(value, true)`, which has two effects:

- **Sync validator:** the field is already invalid and not `valueMissing`, so `publishAllValid` replaces the error with a valid state. The validator is never run on the new value.
- **Async validator:** the call bumps `validationCommitIdRef` before returning early, so the pending result is dropped and nothing replaces it.

I reproduced both. With a validator that always returns "Taken", typing `"bob "` and trimming on blur ends as `data-valid` with no error (sync), or with no validity at all (async). Without the trim, both show "Taken". The base has no path from the `value` prop to validation, so it does not have this problem.

`NumberFieldInput.tsx:101-110` already guards against this with `blockRevalidationRef`. Suggested fix: record that a blur (or Enter) commit just ran, and if the value changes in the same update, call `validation.commit(serializedValue)` instead of `validation.change(serializedValue)`. Clear the flag when no change follows. Add sync and async tests for it.

**2. The description claims a focus fix that is not in the diff, and is wrong on three other points** — `packages/react/src/field/control/FieldControl.tsx:158-163`

- **Focus:** it says a control that unmounts or becomes disabled while focused no longer latches `data-focused`. Nothing in the diff does this, and in jsdom `data-focused` stayed set in both cases. The bug itself is pre-existing; the claim that it is fixed is the problem.
- **`processedValueRef`:** it does not exist. The code returns early for controlled inputs instead.
- **`clearErrors`:** the "Open question" says this PR does not call `clearErrors(name)` on programmatic changes. Line 110 does.
- **`details.cancel()`:** it is described as stopping the internal handling. For uncontrolled inputs, `setDirty` and `setFilled` still run (lines 149-150). That is reasonable because the DOM keeps the typed text, but the description should say so.

Either add the focus fix with a test or drop the claim, and update the rest before this text becomes the merge record.

## Suggestions

**Consider: 3. Controlled inputs no longer honour a prevented change (regression)** — `packages/react/src/field/control/FieldControl.tsx:142-157`

The `nativeEvent.defaultPrevented` guard now sits after the controlled early return, so it only protects uncontrolled inputs. If the consumer still stores the value, the prop sync clears server errors and validates anyway. Running the scenario from the existing "change is prevented" test with a controlled value cleared the server error and called `validate` once; the uncontrolled version kept the error and made no call. `event.preventBaseUIHandler()` in a controlled `onChange` is bypassed the same way.

If this is intended, state it in the comment and add a controlled test. Otherwise, carry the prevented flag into the sync callback and skip `clearErrors` and `validation.change` for that update.

**Consider: 4. Field state stops updating when `value` starts as `undefined` or stays `null` (regression)** — `packages/react/src/field/control/FieldControl.tsx:144-146`

The early return checks `isControlled`, but the sync skips whenever `serializedValue` is `undefined`. When the two disagree, neither path runs:

- **`undefined`, then a string** (for example `value={user?.name}`): `useControlled` keeps its initial uncontrolled mode, so `serializedValue` stays `undefined`. Typing `a`, `ab`, `abc`, then clearing the input called `validate` once in total and left the empty field dirty and filled.
- **A constant `null`:** typing changed the DOM but never set dirty or filled.

React and Base UI warn about these usages, so they are not supported, but the base still tracked them through `onChange`. Changing the condition to `if (serializedValue !== undefined)` keeps the old behaviour. The cost is one duplicate validation on a `null`-to-string transition.

**Consider: 5. Clearing a required input after a successful submit now shows a "required" error** — `packages/react/src/field/control/FieldControl.tsx:114`

After any submit attempt, `onSubmit` mode validates on every change. A form that calls `setValue('')` in `onFormSubmit` therefore validates the empty value straight away. I confirmed this with a `required` controlled input: the submit succeeded, then the field became `data-invalid` with the native constraint message. On the base, a programmatic change did not validate.

`NumberField` behaves the same way today, so this matches the sibling controls. It is much more visible on text inputs, though, because clear-on-success is a common pattern there. Please decide this deliberately. If it stays, document how to reset a form cleanly (for example, by re-keying `Form` or `Field.Root`) and mention the change in the release notes.

**Consider: 6. `data-filled` goes stale when a control remounts with an empty value (regression)** — `packages/react/src/field/control/FieldControl.tsx:99-103`

The mount effect can only set filled to `true`. The old effect also set it to `false` when the controlled value was `''`. If a control unmounts with `"abc"`, the value is cleared, and the control mounts again, `useValueChanged` sees no change and the empty field keeps `data-filled` (reproduced). For controlled inputs, call `setFilled(serializedValue !== '')` on mount.

**Consider: 7. Several of the new behaviours have no test** — `packages/react/src/field/control/FieldControl.test.tsx:142-167`

The programmatic test only covers going from empty to filled. I found no test in the field, input or form suites for:

- a programmatic change clearing a `Form` server error (line 110 of the source);
- a programmatic change resolving a visible validation error;
- a programmatic change discarding a pending async result for the old value;
- a consumer rejecting or rewriting the typed value, which is the stated reason for the early return.

The second and third are behaviours the description uses to justify the change.

## For information

**FYI: 8. Two side effects of the new design** — `packages/react/src/field/control/FieldControl.tsx:93`

- On submit, `validate` now receives the serialized value. `value={5}` arrives as `"5"`, where the base registered the number. This matches what change and blur already passed, but a validator that checks for a number on submit will notice.
- In `onChange` mode, a controlled keystroke renders the control twice, because validity is published from a layout effect. The new "renders once per keystroke" test runs in the default `onSubmit` mode, where I also measured one render.

## Five-axis summary

- **Correctness:** items 1 and 3-6. Item 1 is the blocker.
- **Readability:** the code is short and clear, and the comment explaining the early return helps. The description is out of date (item 2).
- **Architecture:** `useValueChanged` is the established pattern here. What is missing is the blur guard that `NumberField` needed for the same pattern.
- **Security:** no concerns; no new input sinks or dependencies.
- **Performance:** one extra render per controlled keystroke in `onChange` mode (item 8); not a blocker.

The size is fine: two files, +197/−26, one logical change.

## Verification

- **Existing tests:** the field, fieldset, input and form suites pass in jsdom (303 passed, 9 skipped).
- **Scratch probes:** items 1-6 and 8 were reproduced with tests run from the private work directory against the reviewed source. They print the resulting state rather than assert on it.
- **Base comparison:** statements about the base come from reading its code; I did not run it.
- **Not run:** the condition-inversion experiment, because the task does not explicitly permit testing a modified copy. The build, type check and browser tests were also not run. None of the suggested fixes have been tested.
- **Author's evidence:** the packet shows a bundle-size and benchmark report and a deploy preview for commit `6a40cf1`, not the reviewed head. It contains no test results or manual testing notes.

## Merge recommendation

**Request changes.** Fix item 1 with tests and correct the description (item 2). Items 3-7 are worth resolving or answering but do not block the merge.
