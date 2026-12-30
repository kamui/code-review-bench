## Review: jonhadfield/soba#195 — refactor: resolve SonarQube findings

### Context

Reviewed `main...review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`. The checkout was clean before review checks and remained clean afterward. The change extracts helpers for provider backup selection, startup configuration logging and validation, scheduling, and notification titles; it also consolidates test assertions and removes an identical GitLab test.

### Findings

None. The changed code preserves the inspected behavior, and the test refactor retains the existing Gitea assertions.

### Five-axis review

- **Correctness:** No behavior regression found in the changed provider checks, startup logging, scheduled and one-shot execution, or notification title selection.
- **Readability & simplicity:** The helpers give the extracted behaviors clear names. The test helpers keep assertions grouped by scenario.
- **Architecture:** The extracted functions remain in the owning internal package, and the shared notification title helper serves the existing Telegram, ntfy, and Slack call sites.
- **Security:** No new trust boundary or credential handling issue was introduced in the reviewed changes.
- **Performance:** The provider loop and new helper calls do not introduce a material performance concern.

### Verification

`git diff --check main...review-head` passed. The targeted `go test ./internal/ -count=1` command did not run: the Go shim attempted to install Go 1.25.1, but network access and writes to its cache are unavailable. The packet reports that the author ran the full test suite, build, vet, and lint locally; those results could not be independently reproduced here. I did not perform the condition inversion experiment because the execution policy does not authorize testing a disposable copy in the private work directory.

### Verdict

**Approve** — no review-blocking findings identified.
