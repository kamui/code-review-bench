# Review: `main...review-head`, `[field] Sync controlled value changes with field state` (14d39e5d1)

Fixed point: `main` (30b8ea200). 2 files, 1 commit. Spec source: the pull-request description, because there is no originating issue. Line numbers refer to the head commit.

## Standards

One documented-standard breach, inherited from an existing import, and three judgement calls. All are low severity.

The documentation says very little about this kind of code. `CONTRIBUTING.md` covers docs pages, demos and generated files, and defers to the `mui/material-ui` guide, which is unavailable offline. `test/README.md` is the only document whose rules apply to this diff. Nothing documented governs the `FieldControl.tsx` hunks. Lint, prettier and tsc were not run.

### Documented standards

#### S1. New tests use `createRenderer` from the wrong module

- **Where:** `packages/react/src/field/control/FieldControl.test.tsx:3`, used by the seven new tests at lines 47, 97, 116, 142, 169, 179 and 189.
- **Type:** Hard violation by the letter, low severity. The import line predates this change; the diff adds seven tests on top of it.
- **Rule:** `test/README.md`, "Writing tests": "For all unit tests, please use the return value of `createRenderer` from `#test-utils`."
- **Code** (line 3 is unchanged context, line 67 is new):
  ```tsx
  import { createRenderer, fireEvent, screen } from '@mui/internal-test-utils';
  ...
  renderNonStrict(<App />);
  ```
- **Why it matters:** The `#test-utils` wrapper (`packages/react/test/createRenderer.ts`) renders inside `await act(async …)`, so async effects are flushed before assertions. The shared renderer doesn't add that. The new tests assert on effect-driven state and exact render counts. Only 11 test files under `packages/react/src` import it this way, and this file already imports other helpers from `#test-utils`.
- **Fix:** Import `createRenderer` from `#test-utils`, keep `fireEvent` and `screen` where they are, and `await` the `renderNonStrict(...)` calls at lines 22 and 67. This could be a follow-up.

#### S2. Mock call inspected by hand instead of with a matcher

- **Where:** `packages/react/src/field/control/FieldControl.test.tsx:143, 166`
- **Type:** Judgement call, because the rule is worded as a preference. Very low severity.
- **Rule:** `test/README.md`, "Writing tests": "Prefer expressive built-in matchers…"
- **Code:**
  ```tsx
  const validate = vi.fn((_value: unknown) => null);
  ...
  expect(validate.mock.lastCall?.[0]).toBe('external');
  ```
- **Why it matters:** The unused `_value` parameter appears to exist only so that `lastCall?.[0]` type-checks. A matcher would also give a clearer failure message. The existing test at line 94 uses the same pattern, so the change is locally consistent.
- **Fix:** `expect(validate).toHaveBeenLastCalledWith('external', expect.anything())`. The second argument is `formValues`.

### Baseline smells (all judgement calls)

#### S3. Possible Duplicated Code: the field-state sync is written twice in one component

- **Where:** `packages/react/src/field/control/FieldControl.tsx:110-114` and `148-156`
- **Type:** Judgement call, low severity.
- **Code:**
  ```tsx
  // useValueChanged (new)
  clearErrors(name);
  setDirty(serializedValue !== (validityData.initialValue ?? ''));
  setFilled(serializedValue !== '');

  validation.change(serializedValue);
  ```
  ```tsx
  // onChange (uncontrolled path)
  // `validation.change` reads `markedDirtyRef`, so update dirty before validating.
  setDirty(inputValue !== (validityData.initialValue ?? ''));
  setFilled(inputValue !== '');
  ...
    clearErrors(name);
    validation.change(inputValue);
  ```
- **Why it matters:** The dirty rule, the filled rule and the "dirty before validate" ordering now live in two places, and the comment explaining the ordering is on only one of them. A later edit to one path could make controlled and uncontrolled inputs disagree. Making these calls inside `useValueChanged` is the established pattern in `CheckboxRoot`, `SwitchRoot` and `RadioGroup`, so only the two copies in this file are flagged. The copies aren't identical: `onChange` gates only the last two calls.
- **Fix:** Extract a small local helper for the shared part, e.g. `updateDirtyAndFilled(nextValue: string)`, and keep the ordering comment there. At minimum, repeat the comment in the new block.

#### S4. Possible Duplicated Code: render-count harness copied between tests

- **Where:** `packages/react/src/field/control/FieldControl.test.tsx:24-30` and `54-62`
- **Type:** Judgement call, low severity.
- **Code** (in both tests):
  ```tsx
  render={(props) => {
    renderCountRef.current += 1;
    return <input {...props} />;
  }}
  ```
- **Why it matters:** Minor. Both copies must change together if the counting method changes.
- **Fix:** Optional: a small shared helper that returns the ref and the render function. Leaving it is reasonable.

No instances of the other baseline smells were found.

### Observations outside this axis

The Standards reader noted these from the code without reproducing them. They are not standards findings.

#### O1. Stale comment

- **Where:** `packages/react/src/field/control/FieldControl.tsx:152-153`
- "Workaround for react/issues/9023" now sits above a condition that also checks `!details.isCanceled`, which is unrelated to that issue.

#### O2. Canceled changes still update dirty and filled

- **Where:** `packages/react/src/field/control/FieldControl.tsx:148-156`
- For uncontrolled inputs, a canceled change skips validation but still updates dirty and filled. The new test at line 189 checks only validation. This may be intentional, since the DOM value has already changed.

#### O3. `null` values never sync

- **Where:** `packages/react/src/field/control/FieldControl.tsx:83-86, 106, 144`
- With `value={null}` (not allowed by the types), `isControlled` is true but `serializedValue` is `undefined`. `onChange` returns early and the watcher does nothing, so typing never syncs field state.

#### O4. Numeric initial values become strings

- **Where:** `packages/react/src/field/control/FieldControl.tsx:93`
- Registration now receives the string form, so the captured `validityData.initialValue` for `value={5}` becomes `"5"`. Check whether that is visible to consumers through `Field.Validity`.

#### O5. The "rejects or rewrites" claim is untested

- **Where:** `packages/react/src/field/control/FieldControl.tsx:142-143`
- The comment says a value the consumer "rejects or rewrites" never reaches field state. No new test covers either case.

## Spec

The core sync works, but one promised fix is missing, several behaviours regress from `main`, and the description no longer matches the code in two places. Findings are ordered most severe first. P1 to P9 were confirmed with scratch tests run against head and against an extracted copy of `main`, except the missing `processedValueRef` in P7, which was confirmed by search. P10 comes from reading the test file. The existing `FieldControl.test.tsx` passes on head (26 passed, 1 skipped).

### P1. The focus-latch fix is not implemented

- **Where:** `packages/react/src/field/control/FieldControl.tsx:117-123` and `158-168`
- **Category:** (a) missing requirement
- **Spec:** "A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path."
- **What the code does:** The diff has no code for this. The only `setFocused(false)` is still in `onBlur` (line 163). There is no unmount cleanup and no effect on `disabled`.
- **Scenario:** Focus the control, then unmount it or set `disabled`. `Field.Root` keeps `data-focused` in both cases, exactly as on `main`.
- **Why it matters:** A promised bug fix is absent, and no test covers it.
- **Fix:** Add a layout effect that calls `setFocused(false)` when `disabled` becomes true while focused, and one that does so on unmount. Test both.

### P2. Normalizing the value on blur erases the validation error that blur just produced

- **Where:** `packages/react/src/field/control/FieldControl.tsx:105-115`
- **Category:** (c) implementation looks wrong; regression from `main`
- **Spec:** "Setting the value from code … updated the input text but not filled, dirty, or validity, so a resolved error stayed visible and a pending async validator for the old value could still publish."
- **Scenario:** `validationMode="onBlur"`, a controlled value, and `onBlur={() => setValue(v => v.trim())}`. The user types `"ab "` and blurs.
- **Sync validator:** The blur handler commits and gets "Too short". The trimmed value then triggers `validation.change('ab')`, which outside `onChange` mode is `commit(value, true)`. That path calls `publishAllValid` without running `validate`, so the error disappears although `"ab"` is still invalid.
- **Async validator:** The same call bumps `validationCommitIdRef`, so the in-flight blur result is dropped. Nothing re-runs it, and "Taken" never shows.
- **On `main`:** Both errors show.
- **Why it matters:** Trimming or formatting on blur is common, and the field silently reads as valid. The spec wants *resolved* errors cleared, but this one is unresolved. The claim that "`Field.Control` needs one guard the others do not" also overlooks that `NumberFieldInput` already guards this case with `blockRevalidationRef` (`packages/react/src/number-field/input/NumberFieldInput.tsx:101-110`).
- **Fix:** Add an equivalent guard, or re-commit the normalized value when a blur commit happened in the same update.

### P3. `details.cancel()` only partly stops internal handling

- **Where:** `packages/react/src/field/control/FieldControl.tsx:138-157`
- **Category:** (c) implementation looks wrong
- **Spec:** "`details.cancel()` in `onValueChange` now stops the internal handling. It was ignored."
- **Uncontrolled:** `setDirty` and `setFilled` (lines 149-150) run before the `isCanceled` check (line 153). A canceled change still sets `data-dirty` and `data-filled`. Only `clearErrors` and validation are skipped.
- **Controlled:** The handler returns at line 144 without looking at `isCanceled`. If the consumer stores the value and also calls `cancel()`, `useValueChanged` still clears errors and validates (1 `validate` call, server error removed). That is the same as on `main`, so cancel is still ignored here.
- **Ambiguity:** In the uncontrolled case the DOM keeps the typed text, so updating dirty and filled may be intended. If so, the spec sentence should say cancel only skips validation and error clearing. The controlled case may also be defensible, because the consumer accepted the value.
- **Why it matters:** The described behaviour holds for only part of the handling. The new test checks only `validate`, and only uncontrolled.
- **Fix:** Return right after `onValueChange` when canceled. For controlled use, record the canceled value so its echo is skipped.

### P4. A natively prevented change is no longer respected for controlled inputs

- **Where:** `packages/react/src/field/control/FieldControl.tsx:142-156`
- **Category:** (c) implementation looks wrong; regression from `main`
- **Spec:** "`processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice."
- **What the code does:** The early return for controlled values skips the `event.nativeEvent.defaultPrevented` check (line 153). The prop echo then calls `clearErrors` and `validation.change` unconditionally.
- **Scenario:** A native listener calls `preventDefault()` on the input event of a controlled control, and the consumer stores the value. `main` does not validate and keeps the server error. Head validates once and clears the error.
- **Why it matters:** An existing opt-out stops working for controlled inputs. The existing "change is prevented" test covers only uncontrolled.
- **Fix:** The same mechanism as P3.

### P5. Code calls `clearErrors(name)`; the spec says it does not

- **Where:** `packages/react/src/field/control/FieldControl.tsx:110`
- **Category:** (c) spec contradiction
- **Spec:** "The sibling controls also call `clearErrors(name)` when their value changes. This PR does not, so a programmatic change clears a server error on a Switch but not on an Input. I can align it either way."
- **What the code does:** The `useValueChanged` callback calls `clearErrors(name)`. A programmatic change on a named field inside `<Form errors>` removes the server error. On `main` it stays.
- **Why it matters:** The author poses this as an open question for reviewers, but the code has already answered it. Reviewers relying on the description would approve the opposite behaviour.
- **Ambiguity:** The code matches the siblings and may well be the better behaviour. The user-typing path also depends on this call for controlled inputs, so it cannot simply be deleted.
- **Fix:** Settle the question, then correct the description or the code, and add a test.

### P6. `data-filled` sticks when a control is replaced by an empty controlled one

- **Where:** `packages/react/src/field/control/FieldControl.tsx:99-103`
- **Category:** (c) implementation looks wrong; regression from `main`
- **Spec:** "Setting the value from code, such as a clear button or a form library reset, updated the input text but not filled…"
- **What the code does:** The old effect called `setFilled(false)` for `value === ''`, including on mount. The new mount effect only ever sets `true`, and `useValueChanged` does not fire on mount.
- **Scenario:** Inside one `Field.Root`, `<Field.Control key="1" value="abc">` is replaced by `<Field.Control key="2" value="">`, for example by a key-based reset or by swapping email for phone. The input is empty but `data-filled` stays. `main` clears it.
- **Why it matters:** Filled state goes stale in a case that worked before. `SwitchRoot` sets filled in both directions on mount.
- **Fix:** Use `setFilled(Boolean(validation.inputRef.current?.value))` in the mount effect.

### P7. `processedValueRef` does not exist; a different design shipped

- **Where:** `packages/react/src/field/control/FieldControl.tsx:142-146`
- **Category:** (a)/(c) description and code disagree
- **Spec:** "`Field.Control` needs one guard the others do not, because it has two paths: the DOM change event and the controlled prop. `processedValueRef` records the value the change handler just handled…"
- **What the code does:** There is no such ref anywhere in `packages/react/src`. Controlled changes skip the handler's internal work entirely and sync only from the prop. The stated goal, one validation per keystroke, is met.
- **Why it matters:** This brings an undocumented behaviour change. If the consumer does not change `value` in response to typing, the field no longer updates dirty, filled or validity, and `validate` is not called. On `main` it was called once.
- **Ambiguity:** An inline comment states this is deliberate, and it is arguably better than the described design. It is also the root of P4 and the controlled half of P3.
- **Fix:** Update the description to the shipped design and note the behaviour change, or implement the ref.

### P8. Clearing a required field after a successful submit now shows a "required" error

- **Where:** `packages/react/src/field/control/FieldControl.tsx:105-115`
- **Category:** Consequence of the spec; may be intended
- **Spec:** "Setting the value from code, such as a clear button or a form library reset…"
- **Scenario:** `<Form onFormSubmit={() => setValue('')}>` with a controlled `required` control in the default `onSubmit` mode. After a valid submit, the cleared field becomes `data-invalid` and shows its `valueMissing` error. On `main` it stays clean.
- **Cause:** A submit was attempted, so changes fully validate, and `markedDirtyRef` stays true.
- **Ambiguity:** `Switch` behaves the same on both versions, so this is parity with the siblings.
- **Why it matters:** It is still a visible change for a very common pattern, and the spec names resets as a motivating case without mentioning it.
- **Fix:** Call it out in the description or release note, or decide how resets should behave.

### P9. The description overstates the bug on `main`

- **Where:** `packages/react/src/field/control/FieldControl.tsx:99-103` (the effect it replaced)
- **Spec:** "a value set from code had no path at all" and "not filled"
- On `main`, an effect keyed on `valueProp` already synced `data-filled`, confirmed by a passing test on `main`. Only dirty and validity were missing.

### P10. Promised behaviour without tests

- **Where:** `packages/react/src/field/control/FieldControl.test.tsx:97-201`
- No tests cover the focus latch, a stale async validator, clearing a resolved error, array values, cancel on a controlled input, or server errors on a programmatic change.

### Scope creep

None of substance. The rewrite of the "avoids rerendering" test is reasonable, because the old wrapper did not count `Field.Control`'s own renders.

### Spec claims that hold

- Dirty clears for numeric and array values.
- A programmatic change clears a resolved error.
- A pending async validator for the old value no longer publishes.
- A controlled keystroke validates once.
- All nine named siblings sync through `useValueChanged` (checked by reading only).

## Summary

Standards: 4 findings plus 5 off-axis observations, worst is S1 (new tests use `createRenderer` from the wrong module). Spec: 10 findings, worst is P1 (the promised `data-focused` latch fix is not in the code).
