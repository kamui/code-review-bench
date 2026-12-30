## Review: jonhadfield/soba#195 — refactor: resolve SonarQube findings

**Approve** — Ready to merge. The refactor removes repeated provider, scheduling and notification logic. I found no blocking regression.

### Findings

**FYI** `internal/backup.go:348–364` — **Pre-existing false success with a URL alone.** With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, validation counts the URL as a credential. Dispatch requires a token, so no provider runs and the one-shot command exits successfully with zero backups. The same counting logic exists in `main` at lines 325–336. In a separate fix, count a provider only when its token is present and add URL-only cases to the no-provider test.

**FYI** `internal/backup.go:101` — **One fewer duplicate Bitbucket warning.** With complete API credentials, `||` now skips the OAuth lookup during dispatch. If `BITBUCKET_SECRET_FILE` points to a missing file, validation and `Bitbucket()` still warn, but dispatch no longer repeats the warning. This qualifies the PR’s claim of unchanged log output.

**Optional:** `internal/backup.go:473–478` — **Reuse the working directory resolver.** The extracted `createWorkingDir` retains the old copy of the path selection logic. Creation and cleanup could drift if the default changes. Use `workingDIR := resolveWorkingDir(backupDIR)` here, as the cleanup path already does.

### Five-axis review

- **Correctness** — Provider order, interval precedence, immediate start for interval jobs, error propagation and all three notification titles are preserved. The removed GitLab test was identical to the retained test. Both Gitea cases still check directory membership, entry counts and repository prefixes.
- **Readability** — `Run` now shows startup steps in order. The Gitea helpers name the expected outcomes and use `t.Helper()`.
- **Architecture** — A single job registration path serves both schedules, and three notification senders share one title selector. All new helpers have callers.
- **Security** — The Dockerfile quotes the release URL and preserves HTTPS restrictions and the nonroot runtime user. No new credential values are logged.
- **Performance** — Dispatch still runs each configured provider once. The Dockerfile combines setup into one layer with the same packages.

### Verification

- Verified a clean `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642` before and after checks. Reviewed `main...review-head` from merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`.
- `git diff --check`, the Go build and `go vet ./...` passed. I used the installed Go 1.26.5 toolchain because Go 1.25.1 was unavailable offline.
- `go test ./internal/ -count=1 -v` stopped when the sandbox denied a loopback socket to `TestGithubRepositoryBackupWithMockAPI`. Excluding that test, 22 top-level tests passed and 16 skipped. Live provider checks lacked credentials or network access.
- Docker, SonarQube and `golangci-lint` were not run. I skipped condition inversion because the checkout was read-only and the task did not authorize testing a modified disposable copy.
