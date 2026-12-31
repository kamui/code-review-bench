## Review: Kubernetes #141463 — Remove the scheduler’s core validation import

### Context

Reviewed `main...review-head` from `6bb42350227f0a714f4730165e7ba622c69bd99e` to `d9cf69d74a25a209e79c7061ff86a14ab4b4b634`. The change removes a dependency that would complicate moving the scheduler to staging.

### Findings

No regressions or merge blockers found.

### Five-axis review

- **Correctness.** The local limit matches the API’s 1,024-byte check in `pkg/apis/core/validation/events.go:183`. Messages at or below the limit pass through unchanged. Longer messages retain the first 1,020 bytes and the four-byte ` ...` suffix.
- **Readability.** The constant’s comment identifies the authoritative definition and explains why the scheduler can keep a conservative limit.
- **Architecture.** Removing the last direct import and its allowlist entry prevents the dependency from returning. The API server retains responsibility for validation.
- **Security.** The same event data reaches the same validation path. The change adds no new input or privilege boundary.
- **Performance.** The length check, slice and suffix concatenation preserve the existing runtime cost.

### Verification

I confirmed a clean `review-head` at `d9cf69d74a25a209e79c7061ff86a14ab4b4b634` before and after verification. The packet supplied no author test results. The scheduler package built, and the focused scheduling, failure-reason and failure-handling tests passed in two runs after the combined command timed out. Import Boss passed for `./pkg/scheduler/...`, and `git diff --check` passed.

The existing scheduler tests use `truncateMessage` to derive expected messages, so they lack an independent boundary check. This predates the PR. I verified the limit and truncation arithmetic against the base by inspection. The change adds no condition to invert, and the execution policy did not authorize testing a modified disposable copy.

### Verdict

**Approve** — Ready to merge.
