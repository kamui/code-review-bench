## Review: #195 — refactor: resolve SonarQube findings

### Context

Reviewed all four files in `main...review-head`. The goal is to simplify backup orchestration, notifications, tests, and the Dockerfile while preserving behavior.

### Findings

**FYI** `internal/backup.go:351–364` — Pre-existing on `main`. An API URL alone can pass provider validation. With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, the URL increments `count`, but dispatch requires the token. A one-shot run can therefore exit successfully without backing up anything. In a separate fix, count only the token for these providers and add URL-only validation tests.

**FYI** `internal/backup.go:101` — This PR changes the frequency of one Bitbucket warning. With complete API credentials, `||` skips the OAuth lookup. If `BITBUCKET_SECRET_FILE` points to a missing file, each run emits one fewer warning than on `main`. Validation and `Bitbucket` still report it, and credential selection is unchanged. Qualify the PR’s claim of identical log output.

**Optional:** `internal/backup.go:473–478` — The extracted `createWorkingDir` retains a duplicate of `resolveWorkingDir` from `main`. Setup and cleanup could choose different paths if only one copy of the fallback rule changes. Use `workingDIR := resolveWorkingDir(backupDIR)` here.

**Optional:** `internal/notify.go:31–40` — The offline tests never exercised `backupStatusTitle`. One branch change now affects Telegram, ntfy, and Slack together. Add a table test for success `(1,0)`, mixed results `(1,1)`, failure `(0,1)`, and the existing failure title for `(0,0)`.

### Five-axis assessment

- **Correctness** — Provider order, interval precedence over cron, immediate start for interval jobs, and notification titles match `main`. The removed GitLab test was an exact duplicate. Both Gitea scenarios retain their directory, count, and prefix assertions.
- **Readability** — `Run` now makes the startup sequence clear. All new helpers have callers.
- **Architecture** — The provider loop and shared job registration remove repeated branches. The changes stay within existing package boundaries.
- **Security** — The Dockerfile quotes the download URL and retains the nonroot runtime user. I found no new credential exposure or dependency changes.
- **Performance** — Dispatch still runs each configured provider once, sequentially. The refactor adds no network calls or unbounded work.

### Verification

- Verified a clean `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642` before and after checks. The merge-base matched the packet.
- `git diff --check main...review-head`, the Go build, and `go vet ./...` passed with Go 1.26.5.
- `go test ./internal/ -count=1 -v` stopped when the sandbox denied the local listener for `TestGithubRepositoryBackupWithMockAPI`. With only that test excluded, 22 top-level tests passed and 16 live tests skipped. The filtered run did not exercise provider dispatch or scheduling.
- Docker was unavailable. I did not rerun SonarQube or golangci-lint. I skipped condition inversion because the checkout was read-only and the task did not authorize testing a modified disposable copy.

### Verdict

**Approve** — The refactor removes duplication and preserves backup execution. The warning difference is nonblocking, and the URL-only validation issue predates this PR.
