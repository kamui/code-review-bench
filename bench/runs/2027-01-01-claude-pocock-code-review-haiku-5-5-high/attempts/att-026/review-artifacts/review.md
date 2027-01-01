# Code review: `main...review-head` (mui/base-ui#5460, "[field] Sync controlled value changes with field state")

Fixed point: `main` (30b8ea2004fa999bed151204208676c6c0a9d261). Head: `review-head` (14d39e5d1ad6b7aca2fb067415dba09c6bea219b). Diff: 2 files, +197 / −26. Commits: `14d39e5d1 [field] Sync controlled value changes with field state`.

## Standards

- **`packages/react/src/field/control/FieldControl.tsx:104`** · Standards · Duplicated Code (baseline smell), backed by the documented rule "Avoid duplicating logic where necessary" (AGENTS.md, Code guidelines) · judgement · *Controlled and uncontrolled change paths repeat the same field-state sync.*
  - The `useValueChanged` callback (lines 104–114) runs `clearErrors(name)`, `setDirty(serializedValue !== (validityData.initialValue ?? ''))`, `setFilled(serializedValue !== '')` and `validation.change(serializedValue)`. The `onChange` handler (around lines 149–157) runs the same four steps with `inputValue`.
  - Why it matters: the dirty/filled formula and the "update dirty before validating" ordering now live in two places. A future change to one path can drift from the other.
  - Why judgement: the AGENTS.md rule is written about sharing logic between components, and "where necessary" hedges it. The two sites also differ in one respect: the uncontrolled path only clears errors and validates when the event is not `defaultPrevented` or canceled, while it sets dirty and filled unconditionally.
  - Suggested fix: extract a helper that sets dirty and filled from a value, and call it from both paths. Keep the clear-errors and validate step as a second helper, so the uncontrolled branch can still guard it. Move the ordering comment onto the shared helper.

  Checked and not flagged: the new import of `useValueChanged` uses an existing internal utility; the layout effects use `useIsoLayoutEffect`; no new error messages were added, so the error-code rules do not apply; no public props or JSDoc changed, so `docs:api` is not triggered; the new tests use Vitest matchers and `vi.fn` only; the commit subject follows `[field] Imperative summary`.

  Total findings: 1 (0 hard, 1 judgement).

**Standards summary:** 1 finding (0 hard, 1 judgement). Worst issue in this axis: `FieldControl.tsx:104`, Duplicated Code (judgement).

## Spec

Spec source: the pull-request body (no originating issue is linked; the PR body is the only statement of intent).

- **`packages/react/src/field/control/FieldControl.tsx:158`** · Axis: Spec · Category: (a) · Missing requirement: focus latch on unmount/disable
  - Spec: "A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path."
  - Why it matters: the diff does not touch focus handling. `onFocus` sets `setFocused(true)` (line 159), and nothing clears it when the control unmounts or becomes disabled. The only other `setFocused` call is the autoFocus layout effect (line 121). `FieldRoot.tsx` has no related cleanup either, so `data-focused` stays latched in that path.
  - Suggested fix: add a layout effect that calls `setFocused(false)` on unmount and when `disabled` becomes true while focused, plus a test for each path.

- **`packages/react/src/field/control/FieldControl.tsx:142`** · Axis: Spec · Category: (a) · Partial: the named `processedValueRef` guard is absent
  - Spec: "`processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice."
  - Why it matters: there is no `processedValueRef`. The diff instead returns early from `onChange` for controlled inputs (lines 144–146), so validation runs only through `useValueChanged` (lines 105–115). The stated goal is met: the test at `FieldControl.test.tsx:97` checks for one validation per keystroke. But the PR body describes a mechanism the code does not use, so a reviewer following the body will look for code that is not there.
  - Suggested fix: either add the ref as described, or correct the PR body to describe the early-return approach.

- **`packages/react/src/field/control/FieldControl.tsx:149`** · Axis: Spec · Category: (a) · Partial: uncontrolled cancel does not stop all internal handling
  - Spec: "`details.cancel()` in `onValueChange` now stops the internal handling. It was ignored."
  - Why it matters: `onValueChange` runs first, then `setDirty` and `setFilled` run unconditionally (lines 149–150). The `details.isCanceled` check at line 153 gates only `clearErrors` and `validation.change`. A canceled keystroke therefore still flips `data-dirty` and `data-filled`, which is internal handling the spec says should stop.
  - Suggested fix: return early after `onValueChange` when `details.isCanceled` is true, before any state updates. Add a test that checks `data-dirty` and `data-filled` after a canceled change. The existing cancel test (`FieldControl.test.tsx:189`) checks only `validate`.

- **`packages/react/src/field/control/FieldControl.tsx:144`** · Axis: Spec · Category: (c) · Implemented, but the controlled path bypasses existing gates
  - Spec: "`details.cancel()` in `onValueChange` now stops the internal handling. It was ignored." (applies to controlled fields too)
  - Why it matters: the controlled branch returns before the `defaultPrevented` and `isCanceled` gate (line 153). If a controlled consumer cancels or calls `preventDefault` but still updates `value`, the `useValueChanged` path runs clearErrors, dirty, filled, and validation. The original code suppressed clearErrors and validation in that case. The added comment at lines 142–143 says rewritten values "never reach the field state", but the rewritten value does reach it through the prop. Only the raw typed value is ignored. The comment is misleading.
  - Suggested fix: decide the intended semantics for cancel on controlled inputs. If cancel should win, record the canceled value in a ref and skip the `useValueChanged` handling for it. Correct the comment either way. Add a controlled-cancel test.

- **`packages/react/src/field/control/FieldControl.test.tsx:21`** · Axis: Spec · Category: (b) · Scope creep: existing test rewritten
  - Spec: none of the spec's requirements cover this. It is a test change that is not asked for.
  - Why it matters: "avoids rerendering for uncontrolled input changes" used to count renders of a wrapper component around `Field.Control`. It now counts renders inside a `render` prop on `Field.Control`, so it measures a different thing. This is a reasonable tightening, but it changes an existing assertion without being part of the spec.
  - Suggested fix: keep the original test as it was, and put the stricter render-count check only in the new "renders once per keystroke" test.

**Open question (not counted):** The diff resolves it toward aligning with siblings. `FieldControl.tsx:110` calls `clearErrors(name)` in the `useValueChanged` callback, so a programmatic change clears a server error. The PR body still says "This PR does not", so the body is stale and should be updated.

**Checked and not flagged:** the dirty baseline fix (`serializedValue`) is consistent with `initialValue` capture in `useFieldControlRegistration.ts:97`. The stale async-validator case is covered by `validationCommitIdRef` in `useFieldValidation.ts:269`.

**Total findings: 5** (4 × Spec (a)/(c), 1 × (b)).

**Spec summary:** 5 findings (4 × (a)/(c), 1 × (b)). Worst issue in this axis: `FieldControl.tsx:144`, controlled-path cancel bypass (c).
