# Review: [field] Sync controlled value changes with field state

## Context

Reviewed `review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`. The checkout was clean before verification and remained unchanged. The change adds controlled value synchronization to `Field.Control`, serializes controlled values for dirty tracking, and honors `details.cancel()` in the uncontrolled validation path.

## Findings

### Canceled changes still update Field state and validate

`details.cancel()` is meant to stop Base UI's internal handling, but the uncontrolled path calls `setDirty` and `setFilled` before checking cancellation. In controlled mode, `onChange` returns before checking cancellation, and a changed controlled prop then reaches `useValueChanged`, which clears errors and calls `validation.change`. A consumer that cancels and updates its controlled value therefore still gets internal state updates and validation. The new cancellation test only covers an uncontrolled control. Check cancellation before all internal handling and ensure the controlled prop sync can recognize a canceled originating change.

Location: `packages/react/src/field/control/FieldControl.tsx:144-155`

## Five-axis review

- **Correctness:** Controlled value synchronization covers programmatic changes, but cancellation is not consistently respected (finding above). The added tests cover numeric dirty state, controlled programmatic updates, and uncontrolled cancellation; controlled cancellation and canceled dirty/filled state are not covered.
- **Readability and simplicity:** The value serialization and separate controlled/uncontrolled paths are understandable. No other issue found.
- **Architecture:** Reusing `useValueChanged` matches sibling field controls. No other issue found.
- **Security:** No security issue found in the changed code.
- **Performance:** The focused test verifies steady-state controlled changes render once per keystroke; no additional performance issue found.

## Verification

- Confirmed `git status --short` was empty and `HEAD` matched the reviewed ref before testing. Rechecked after testing; the checkout remained clean at the same ref.
- Ran `TZ=UTC VITEST_ENV=jsdom ./node_modules/.bin/vitest run --project @base-ui/react packages/react/src/field/control/FieldControl.test.tsx`: 26 passed, 1 skipped.
- Did not run the condition inversion experiment because this task does not explicitly permit testing an inverted condition in a disposable copy.

## Verdict

**Request changes** — honor cancellation across the full Field state and validation flow, including controlled prop synchronization.
