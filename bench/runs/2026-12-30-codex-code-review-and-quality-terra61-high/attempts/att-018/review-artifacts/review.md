## Review: Replace scheduler core-validation dependency

### Findings

No findings.

### Five-axis assessment

- **Correctness:** The local limit is 1024, matching `validation.NoteLengthLimit` at the reviewed revision. The comparison, truncation and suffix remain unchanged. No tests were added; existing scheduler tests use the helper but do not directly establish its boundary behavior.
- **Readability:** The constant and its relationship to API validation are explained where they are defined.
- **Architecture:** Removing the validation import and its exception reduces scheduler coupling in line with the stated staging goal.
- **Security:** No change to input handling or security boundaries was identified.
- **Performance:** The replacement does not change the runtime operations on the scheduling failure path.

### Verification

The checkout was clean and `HEAD` was `d9cf69d74a25a209e79c7061ff86a14ab4b4b634`, the supplied review head, before testing and remained clean afterward. The API validation constant and scheduler call site were compared directly. The packet does not state the author's test or build results.

`go test ./pkg/scheduler` was attempted with the supplied offline toolchain and vendor settings, but timed out after five minutes without output; tests and build are therefore not verified. The condition-inversion experiment was not run because the task does not explicitly permit testing a disposable copy. No manual runtime verification was performed.

### Verdict

**Approve** — The change preserves the current behavior and reduces coupling. The focused test did not finish, so a passing scheduler test and build remain unverified and should be confirmed by the normal merge checks.
