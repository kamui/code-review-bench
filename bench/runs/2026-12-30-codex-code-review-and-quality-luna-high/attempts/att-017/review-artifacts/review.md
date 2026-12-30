## Review: scheduler: replace `pkg/apis/core/validation` dependency with local const

Reviewed ref: `review-head` at `d9cf69d74a25a209e79c7061ff86a14ab4b4b634` (base: `main`).

### Context

The change removes the scheduler's dependency on core validation by defining a local note length limit and removing the matching import restriction. The local value is `1024`, matching `NoteLengthLimit` in core event validation.

### Five-axis assessment

- **Correctness:** `truncateMessage` retains the existing byte-length check and suffix truncation behavior. The local limit matches the API validation limit.
- **Readability & simplicity:** The local constant and comment explain the dependency trade-off clearly.
- **Architecture:** Removing the validation import reduces the scheduler's dependency surface, and the import restriction now reflects actual usage.
- **Security:** No security concerns found.
- **Performance:** No performance impact found.

### Findings

None.

### Verification

- The reviewed checkout was clean, and `HEAD` matched `d9cf69d74a25a209e79c7061ff86a14ab4b4b634` before verification.
- `go test ./pkg/scheduler` passed.
- The condition inversion experiment was not run because the task did not explicitly permit testing a disposable copy in the private work directory.

### Verdict

**Approve** — ready to merge.
