## Review: soba#195 — refactor: resolve SonarQube findings

### Context

Reviewed `main...review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`. The working tree was clean. The change extracts provider backup, configuration logging, validation, and scheduling helpers; deduplicates notification titles; simplifies a Gitea test; removes a duplicate GitLab test; and updates the Dockerfile.

### Correctness

No regressions found. Provider credential checks, provider execution order, startup messages, and scheduler options appear preserved by the extractions. Notification title selection retains the previous conditions. The Gitea test helpers retain the assertions from the inline test, and the deleted GitLab test was an exact duplicate.

### Readability & Simplicity

The extracted helpers give the startup and backup flows clearer boundaries. The provider iteration in `collectProviderBackupResults` and shared startup logging helpers reduce repeated code without obscuring the per-provider behavior.

### Architecture

The helpers remain in the package that owns backup orchestration and notification behavior. No new dependencies or unnecessary module boundaries were introduced.

### Security

No new security issue found in the changed Go code. Quoting `${TAG}` in the Docker download URL preserves variable expansion while keeping the URL as one shell argument.

### Performance

No material performance regression found. The provider table is small and the added helper calls do not affect a meaningful hot path.

### Verification

- The reviewed checkout was clean at `review-head` (`136a4850df9aec8cf8813b27ba1533d4a17bc642`); `git diff --check main...review-head` passed.
- Attempted `go test ./internal/ -count=1` with the permitted offline Go environment. The test command did not start: the local `go` shim attempted to install Go 1.25.1, but network access and writes to its tool cache were unavailable.
- The skill's condition-inversion experiment was not performed because this task does not explicitly permit testing a disposable copy in the private work directory.
- The pull-request packet reports that the author ran `go build`, `go vet`, `golangci-lint run`, and the full test suite successfully; those results could not be independently reproduced here.

### Findings

None.

### Verdict

**Approve** — no actionable regressions were found in the reviewed change. The local test suite could not be run in this environment.
