# Code review: `main...review-head`

Fixed point: `main` (30b8ea2004fa999bed151204208676c6c0a9d261). Head: `review-head` (14d39e5d1ad6b7aca2fb067415dba09c6bea219b). Commit list: `14d39e5d1 [field] Sync controlled value changes with field state`. Files: `packages/react/src/field/control/FieldControl.tsx`, `packages/react/src/field/control/FieldControl.test.tsx`. Spec source: the pull-request body (no originating issue).

## Standards

**1. Duplicated Code (baseline smell), judgement call**
- **File:** `packages/react/src/field/control/FieldControl.tsx`, lines 110–114 (new controlled sync) and 149–155 (existing uncontrolled `onChange`).
- **Quoted hunks:**
  - Head 110–114: `clearErrors(name); setDirty(serializedValue !== (validityData.initialValue ?? '')); setFilled(serializedValue !== ''); validation.change(serializedValue);`
  - Head 149–155: `setDirty(inputValue !== (validityData.initialValue ?? '')); setFilled(inputValue !== ''); … clearErrors(name); validation.change(inputValue);`
- **Standard:** `AGENTS.md`, "Code guidelines": "Avoid duplicating logic where necessary." The rule is worded for sharing between components, so it is a soft fit here. The same dirty/filled computation now lives in two places in one component. The two copies are also the same in shape but not identical: the uncontrolled path guards `clearErrors`/`validation.change` with `!defaultPrevented && !details.isCanceled` (line 153), and the controlled path has no such guard.
- **Why it matters:** The dirty/filled rule (`initialValue ?? ''`) now has to be changed in two places. A future edit to one copy could silently diverge from the other.
- **Suggested fix:** Extract the shared part into one local helper, e.g. `syncDirtyAndFilled(nextValue: string)` (`setDirty` + `setFilled`), and call it from both sites. Keep `clearErrors`/`validation.change` at each call site, since only the uncontrolled path is guarded by cancel/`defaultPrevented`. Keep the existing ordering comment at line 148 (`validation.change` reads `markedDirtyRef`) with the helper call.

Checked and compliant (no finding): `useIsoLayoutEffect` is used rather than `React.useLayoutEffect`; `useValueChanged` matches the existing pattern in Checkbox, Switch, Slider, and Form; no `as any`, no new `Error` messages, no public API or JSDoc change; tests use `expect`, `vi.fn`, and jest-dom matchers only. Tooling-enforced, not flagged: import ordering, multi-line call formatting, type correctness.

## Spec

**1. (a) Missing requirement: focus latch on unmount/disable**
- **File:** `packages/react/src/field/control/FieldControl.tsx`, line 119 (focus effect).
- **Spec:** "A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path."
- **Finding:** The diff touches only `FieldControl.tsx` and its test, and neither adds a focus reset on unmount or disable. `FieldRoot.tsx` is also unchanged, and no test covers it.
- **Suggested fix:** In a layout effect, call `setFocused(false)` when `disabled` becomes true, and in its cleanup on unmount. Add a test for both paths.

**2. (c) The named guard is absent; a different mechanism was built**
- **File:** `packages/react/src/field/control/FieldControl.tsx`, lines 142–146 and 105–115.
- **Spec:** "`processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice."
- **Finding:** No `processedValueRef` exists. Instead, for controlled inputs the change handler returns before `setDirty`, `setFilled`, `clearErrors` and `validation.change`, and validation runs only from the `useValueChanged` echo. Double validation is avoided, and the test "validates once when a controlled value is changed by the user" covers that. The consequence is that dirty, filled and validation for a controlled keystroke now depend on the consumer committing the value. The spec's design runs them in the handler.
- **Suggested fix:** Either adopt the spec's guard, or update the spec to describe the echo-only design.

**3. (c) `details.cancel()` is not honoured for controlled inputs that still update state**
- **File:** `packages/react/src/field/control/FieldControl.tsx`, lines 105–115.
- **Spec:** "`details.cancel()` in `onValueChange` now stops the internal handling. It was ignored."
- **Finding:** The `!details.isCanceled` check (line 153) covers only the uncontrolled path. For controlled inputs the echo callback has no access to `details`, so a consumer that calls `cancel()` and then calls `setValue(...)` still gets dirty, filled, `clearErrors` and validation. The cancel test (`FieldControl.test.tsx:189`) does not cover this case because it has no controlled value.
- **Suggested fix:** Carry the cancelled state to the echo, or add a test that pins down the intended behaviour and document it.

**4. (b) Behaviour the spec says the PR does not have**
- **File:** `packages/react/src/field/control/FieldControl.tsx`, line 110 (`clearErrors(name)` inside the `useValueChanged` callback).
- **Spec:** "The sibling controls also call `clearErrors(name)` when their value changes. This PR does not, so a programmatic change clears a server error on a Switch but not on an Input."
- **Finding:** The code now clears server errors on programmatic changes, which contradicts the spec's description of current behaviour. The spec leaves the choice open, so this is a contradiction to resolve, not a decision to make.
- **Suggested fix:** Either remove the `clearErrors` call from the echo callback, or update the PR description to say this aligns with the siblings.

Checked and consistent with the spec: the dirty fix for non-string values. The registration now receives `serializedValue` (`FieldControl.tsx:86–97`), and the baseline and comparison both use the serialized form.

---

**Summary.** Standards: 1 finding (worst: Duplicated Code, `FieldControl.tsx:110`, judgement call). Spec: 4 findings (worst: missing focus-latch fix, `FieldControl.tsx:119`). Findings are not ranked across axes.
