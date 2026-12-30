## Review: mui/base-ui#5460 — Sync controlled value changes with field state

Reviewed `main...review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`. The checkout was clean before verification and remained clean afterward.

### Findings

**Required (P2) — `packages/react/src/field/control/FieldControl.tsx:153`**

`details.cancel()` skips validation, but `setDirty` and `setFilled` have already run at lines 149–150. A canceled uncontrolled change therefore still updates Base UI field state, despite the change description saying cancellation stops internal handling. Move those state updates behind the cancellation check (while preserving the dirty-before-validation ordering), and extend the cancellation test to assert that dirty and filled state remain unchanged.

### Five-axis review

- **Correctness:** Controlled value changes now update registration, dirty/filled state, and validation; numeric values are serialized for comparisons. The cancellation gap above remains.
- **Readability and simplicity:** The added controlled-value synchronization is understandable and follows the existing `useValueChanged` pattern.
- **Architecture:** The behavior stays in `Field.Control`, where the DOM and controlled-prop paths meet. No new dependency or shared abstraction was added.
- **Security:** No security issue found in the changed code.
- **Performance:** The focused render-count test passes, and no material performance issue was found in the changed path.

### Verification

- `git status --short` was empty and `git rev-parse HEAD` matched the reviewed ref before testing. Both were checked again after testing; the checkout remained clean.
- Ran `TZ=UTC VITEST_ENV=jsdom ./node_modules/.bin/vitest run --project @base-ui/react packages/react/src/field/control/FieldControl.test.tsx`: 26 passed, 1 skipped.
- `git diff --check main...review-head` passed.
- The condition-inversion experiment was not performed because the execution policy does not explicitly permit testing a disposable copy in the private work directory.
- The focused-state cleanup described in the packet is not present in the changed implementation; stale focus on unmount appears to be pre-existing behavior, so it is not reported as a regression from this diff.

### Verdict

**Request changes** — fix cancellation so canceled input changes do not update field state.
