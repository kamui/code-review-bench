## Review: refactor: resolve SonarQube findings (#195)

**Approve** — The refactor simplifies provider dispatch, scheduling and notification formatting. I found no blocking regressions.

### Context

I reviewed `main...review-head` against the stated goal of resolving 13 SonarQube findings while preserving behavior and logs. The only output difference I found affects repeated Bitbucket warnings.

### Comments

**FYI** `internal/backup.go:101` With complete Bitbucket API credentials, `||` skips the OAuth file lookups during provider selection. An unreadable OAuth `_FILE` now generates one fewer warning per run because `Bitbucket` still reads both credential sets. Document the reduced warning count in the PR description if exact log parity matters.

**Consider:** `internal/backup.go:475–479` `createWorkingDir` carries forward the same `GIT_WORKING_DIR` fallback as `resolveWorkingDir` at line 140. If the rules diverge, startup could create a different directory from the one the backup uses. Replace lines 475–479 with `workingDIR := resolveWorkingDir(backupDIR)`.

### Five-axis review

- **Correctness** — Provider order, validation errors, interval precedence, immediate interval startup and notification titles match the base. Computing Bitbucket API completeness before map iteration also removes a pre-existing order-dependent double count. The caller only checks whether the count is zero. The surviving GitLab test covers the deleted duplicate, and the Gitea helpers retain the directory and repository assertions.
- **Readability** — Early returns make each provider’s startup settings easier to follow. The Gitea assertions name the expected backup scope.
- **Architecture** — The shared job runner removes duplicate registration and shutdown logic. The three notification channels share one status decision. The extracted helpers have callers, and the change adds no dependencies.
- **Security** — Quoting the release URL keeps the expanded tag in a single shell argument. The Dockerfile retains the package set, and the Go changes expose no new credential values in logs.
- **Performance** — Provider execution stays sequential with the same call count. The extra test scans cover at most two entries after the length assertions.

### Verification

I confirmed a clean `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642` before and after review. The merge-base was `c77f548cbd340d2e744da7c6d92a54372b4b900b`. `git diff --check main...review-head` passed.

The author reports a passing build, vet, lint and full suite. My offline `go test ./internal/ -count=1` stopped before compilation because mise could not install Go 1.25.1 on the read-only filesystem. I verified the changes by source comparison. Provider credentials and Docker were unavailable. I skipped condition inversion because the execution policy authorized Go tests only from the read-only clone root.
