## Review: mui/base-ui#5460, "[field] Sync controlled value changes with field state"

**Reviewed ref:** `14d39e5d1ad6b7aca2fb067415dba09c6bea219b` (`review-head`), against merge-base `30b8ea2004fa999bed151204208676c6c0a9d261`. The checkout was clean at that commit before and after testing. The packet shows the PR as already merged, so treat the items below as follow-up fixes.

**Verdict: Request changes.** The direction is right: serializing the value fixes the stuck dirty state, and syncing from the prop matches the sibling controls. However, there are two regressions (items 1 and 2), and the description does not match the code (item 3).

### Findings

**1. Normalizing a controlled value on blur now erases the blur validation error (regression).** `FieldControl.tsx:105-115`

With `validationMode="onBlur"`, take an input that trims in the consumer's `onBlur` (`onBlur={() => setValue(v => v.trim())}`) and a validator requiring 3 or more characters. Type `"ab  "` and blur.

| | Base | Head |
|---|---|---|
| Sync validator | invalid, "too short" | **`data-valid`, no error** |
| Async validator | invalid, "too short" | **no error, neither valid nor invalid** |

The blur handler commits the untrimmed value. The trimmed prop then reaches `useValueChanged`, which calls `validation.change`. In `onBlur` mode that is `commit(value, true)`, the revalidate path meant for typing:
- **Sync:** the field is already invalid and not `valueMissing`, so `publishAllValid` wipes the custom error.
- **Async:** the call bumps the commit id, which discards the pending blur result. It then returns early without validating again.

No second blur follows, so the field stays that way. A `<Form>` submit validates again, but a standalone field, or the UI before submit, shows a rejected value as accepted.

**Fix (not tested):** for a change that arrives after the control has been blurred (touched, not focused) in `onBlur` mode, run a full `validation.commit(serializedValue)` instead of `validation.change`. Add sync and async tests for it.

**2. Remounting a control with an empty controlled value leaves `data-filled` set (regression).** `FieldControl.tsx:99-103`

The old mount effect called `setFilled(false)` for `value === ''`. The new one only ever sets `true`, and `useValueChanged` does not run on mount. Under one `Field.Root`, going from `<Field.Control key={0} value="abc">` to `<Field.Control key={1} value="">` (a keyed or conditional swap, as in a multi-step input) leaves `data-filled` on an empty input. Base cleared it. Label and floating-label styling keyed on `data-filled` would be wrong.

**Fix (not tested):** add `else if (valueProp === '') { setFilled(false); }` to the mount effect, and add a remount test. The new test "does not set filled state on mount for an empty controlled value" starts from `filled=false`, so it cannot catch this.

**3. The PR description does not match this head.** `FieldControl.tsx:105-158`
- **Server errors:** the "Open question" says this PR does not call `clearErrors(name)` on programmatic changes. Line 110 does. Probe: with `<Form errors={{ pw: 'Wrong password' }}>`, a later `setValue('')` keeps the error on base and removes it on head. A login form that clears the password after a failed attempt, in a later tick than setting `errors`, would lose the message. This matches the sibling controls, but it is the opposite of what a reviewer was told. Decide which you want, then fix the code or the text, and test it.
- **`data-focused`:** the description says a control that unmounts or becomes disabled while focused no longer latches it. No code in the diff does this, and the probe shows it still latches in both cases on base and head (pre-existing, not fixed).
- **`processedValueRef`:** no such ref exists. The double validation is prevented by the `if (isControlled) return` at line 144.
- **`details.cancel()`:** it now stops `clearErrors` and validation, but `setDirty` and `setFilled` (lines 149-150) still run. That is defensible, because the uncontrolled DOM value has already changed, but "stops the internal handling" overstates it.

**4. Consider: resetting after a successful submit now shows a "required" error.** `FieldControl.tsx:105-115`

Take a `required` controlled input in the default `onSubmit` mode with `onFormSubmit={() => setValue('')}`. After a successful submit, base shows no error. Head shows the field invalid with a `valueMissing` message ("Constraints not satisfied" in jsdom), because `submitAttemptedRef` is now true and the programmatic reset is fully validated. This is common in send-message and add-item forms using `Input`. It is consistent with "programmatic changes validate" and, from reading their `useValueChanged` handlers, with sibling controls. So this is your call: document it in the description or release notes, or skip validation for this case.

**5. Optional: several new behaviors have no test.** `FieldControl.test.tsx:142`

From reading the tests (no mutation run, see below), I found no new case for:
- a programmatic change clearing a `Form` error (line 110 of the component)
- a programmatic clear to `''` removing `data-filled`
- a pending async validator for the old value being discarded, which the description claims
- `details.cancel()` leaving an existing server error in place
- a controlled value the consumer rejects or rewrites never reaching field state, which the new comment at lines 142-143 promises

**6. Optional: the two sync paths repeat the same sequence.** `FieldControl.tsx:105-157`

`useValueChanged` and the uncontrolled `onChange` branch both do `setDirty(x !== (validityData.initialValue ?? ''))`, `setFilled(x !== '')`, `clearErrors(name)` and `validation.change(x)`. One `syncValue(x)` helper (with the cancel and `defaultPrevented` guard passed in or kept at the call site) would stop the two dirty rules from drifting apart.

**7. FYI: other observable changes for controlled inputs.** `FieldControl.tsx:85-115` (all probed, base vs head)
- A value loaded after mount (`''` then `'loaded'`) now sets `data-dirty` and, in `onChange` mode, runs `validate`. Base did neither.
- On submit, `validate` now receives `"5"` rather than `5` for `value={5}`. A validator checking `typeof value === 'number'` would change result. Change and blur validation already passed strings.
- The `defaultPrevented` workaround (line 153) no longer applies to controlled inputs: a prevented `input` event that still updates state is now validated. The existing "change is prevented" test covers only the uncontrolled case.

### The five axes
- **Correctness:** items 1-4 and 7.
- **Readability:** clear overall; item 6.
- **Architecture:** reusing `useValueChanged` follows the existing pattern. No new dependencies or dead code found.
- **Security:** no concerns found. The change handles local form state only.
- **Performance:** no concerns found. The new render-count test for controlled typing passes, and the packet reports +82 B gzip.

The change is about 220 lines in one logical unit, which is a reasonable size.

### Verification
- **Existing tests:** the jsdom tests under `field`, `form`, `input` and `fieldset` gave 303 passed and 9 skipped.
- **Probes:** a scratch test outside the clone compared the head control with a copy of the base `FieldControl.tsx`, both using the head's `Field.Root` and `Form`. All 20 cases ran; they log behavior rather than assert it. The source is in `clone-work/scratch/probe.test.tsx`.
- **Condition inversion not done:** the task did not explicitly permit testing a modified copy of the source, so the coverage gaps in item 5 come from reading the tests.
- **Not run:** Chromium tests, any browser or manual check, typecheck, lint and build.
