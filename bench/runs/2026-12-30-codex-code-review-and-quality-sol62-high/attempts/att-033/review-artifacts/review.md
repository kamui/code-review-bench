## Review: jonhadfield/soba#195 — refactor: resolve SonarQube findings

### Findings

**FYI** — `internal/backup.go:101` — With complete Bitbucket API credentials and an unreadable OAuth `_FILE`, the new `||` skips the OAuth lookup during provider selection. `GetEnvOrFile` logs read failures, so each run emits one fewer diagnostic. `Bitbucket` still reads both credential sets and reports the failure. Document the reduced duplicate logging in the PR description, or evaluate both helpers before combining their results if exact log parity is required.

### Five-axis review

- **Correctness** — Provider order, scheduling options, and notification titles match the base. Computing Bitbucket API readiness before map iteration removes a pre-existing double count when OAuth came first. Only a zero count affects validation. The retained GitLab test covers the deleted duplicate, and the Gitea helpers preserve the directory counts and repository prefix checks.
- **Readability** — Provider-specific startup helpers make log order and defaults easier to trace.
- **Architecture** — The shared scheduler path removes duplicate job setup. The three notification channels now share one status decision. I found no orphaned code.
- **Security** — Quoting the release URL keeps the expanded tag in one shell argument. The Dockerfile retains the same packages and user setup.
- **Performance** — Provider calls remain sequential with the same invocation count. The Dockerfile combines two build layers.

### Verification

The checkout was clean before and after review. Local `main...review-head` spans `c77f548cbd340d2e744da7c6d92a54372b4b900b` to `136a4850df9aec8cf8813b27ba1533d4a17bc642`. I could not reconcile the ref identifiers returned during verification with the supplied packet. The local diff matches the four-file manifest and line totals. I could only verify the local range.

The author reports a passing build, vet, lint, and test suite. I limited verification to source review because the head check failed. The execution policy did not authorize condition inversion in a disposable copy. Provider credentials and Docker were unavailable.

### Verdict

**Approve** the reviewed local range. The refactor removes duplicate decisions and preserves backup execution. Approval of the packet’s pinned commit remains unverified.
