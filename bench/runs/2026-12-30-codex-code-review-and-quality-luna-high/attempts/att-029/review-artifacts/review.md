# Review: [field] Sync controlled value changes with field state

## Reviewed ref

`review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`. The checkout was clean before verification, and `HEAD` matched `review-head`.

## Findings

### Controlled value updates bypass cancellation

`packages/react/src/field/control/FieldControl.tsx:144-145` returns from the controlled `onChange` path before checking `event.nativeEvent.defaultPrevented` or `details.isCanceled`. When `onValueChange` cancels the event but updates the controlled value, `useValueChanged` still clears errors, updates field state, and calls `validation.change`. This contradicts the `details.cancel()` contract that cancels Base UI's internal handling and leaves controlled cancellation ineffective. Carry the cancellation decision through the controlled prop echo so the canceled change does not run internal handling.

### FYI — Pre-existing behavior: focus state can remain latched

The PR body says a control that unmounts or becomes disabled while focused no longer latches `data-focused`, but the focus handlers at `packages/react/src/field/control/FieldControl.tsx:158-163` still clear focus only on blur. Disabling or unmounting a focused control does not necessarily fire blur, so the field can remain focused. This behavior predates the PR; the change does not implement the stated fix.

## Five-axis review

- **Correctness:** Controlled cancellation is not honored. Other added paths cover programmatic controlled changes, string serialization for the dirty baseline, and mount-time filled state.
- **Readability & simplicity:** The new flow is understandable, though controlled event processing is split between the event handler and the value-change effect; the cancellation decision needs to cross that boundary.
- **Architecture:** Reusing `useValueChanged` matches sibling controls. No new dependency or problematic boundary was introduced.
- **Security:** No security issue found in the changed code.
- **Performance:** The focused test confirms controlled keystrokes render once per accepted value update; no material performance issue found.

## Verification

- Confirmed clean checkout and `HEAD` match `review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`.
- Ran `TZ=UTC VITEST_ENV=jsdom ./node_modules/.bin/vitest run --project @base-ui/react packages/react/src/field/control/FieldControl.test.tsx`: 26 passed, 1 skipped.
- `git diff --check main...review-head` passed.
- The condition-inversion experiment was not run because the task does not explicitly permit testing a disposable copy in the private work directory.

## Merge recommendation

**Request changes** to preserve cancellation for controlled changes. The focused-state issue is pre-existing, though it is also described as fixed in the PR body.
