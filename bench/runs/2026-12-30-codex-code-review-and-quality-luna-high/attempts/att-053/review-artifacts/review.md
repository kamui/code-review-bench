## Review: kubernetes/kubernetes#141463 — Replace scheduler validation import with local constant

### Context

The change removes the scheduler's dependency on `pkg/apis/core/validation` for `NoteLengthLimit`, defines the same 1024-byte limit locally, and removes the corresponding import restriction. The reviewed ref is `review-head` at `d9cf69d74a25a209e79c7061ff86a14ab4b4b634`; `git status --short` was empty before review commands.

### Findings

None. No concrete regression was identified.

### Five-axis review

- **Correctness:** The existing API validation limit is 1024 bytes. `truncateMessage` retains its prior boundary check and suffix truncation behavior with the same limit.
- **Readability & simplicity:** The local name and comment explain the duplicated limit and its intended relationship to API validation. The edit is small and direct.
- **Architecture:** Removing the scheduler's dependency on the validation package aligns with the stated intent. Removing its import restriction is consistent with removing the import.
- **Security:** No security-relevant behavior or input boundary changed.
- **Performance:** No meaningful runtime cost or hot-path behavior changed; the constant replaces a package reference.

### Verification

Inspected the committed diff, the current API validation constant, and the scheduler's existing `truncateMessage` call sites. `git diff --check main...review-head` reported no whitespace errors. Tests were not run. The condition inversion experiment was not performed because the task did not explicitly permit testing a disposable copy in the private work directory.

### Verdict

**Approve** — ready to merge.
