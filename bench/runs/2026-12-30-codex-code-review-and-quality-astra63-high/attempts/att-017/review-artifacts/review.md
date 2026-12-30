## Review: soba#195 — refactor: resolve SonarQube findings

### Context

Reviewed `main...review-head` across all four changed files. `git status --short` was empty before and after verification, and `HEAD` matched `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`.

### Findings

**FYI** Logging change at `internal/backup.go:101`. With `BITBUCKET_EMAIL` and `BITBUCKET_API_TOKEN` set, `||` now skips the OAuth lookup. If `BITBUCKET_SECRET_FILE` points to a missing file, this removes one duplicate warning per run. Validation and `Bitbucket` still read the file (`internal/backup.go:695`, `internal/bitbucket.go:21`), and the API token still wins. Qualify the PR’s claim of identical log output to mention the reduced warning count.

**Optional:** Pre-existing validation gap at `internal/backup.go:351–364`. With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, `checkJustTokenProvider` counts the URL as a credential (`internal/constants.go:140–154`). Dispatch skips the provider without its token (`internal/backup.go:109–118`). A one-shot run then exits successfully with no backups because the empty result has zero failures. The same path exists on `main`. In a separate fix, count only providers with the required token and add URL-only validation tests for both providers.

**Optional:** Pre-existing duplication at `internal/backup.go:474–478`. `createWorkingDir` repeats the override and fallback in `resolveWorkingDir` (`internal/backup.go:140–146`). Keeping two copies risks startup and cleanup selecting different directories after a future change. Use `workingDIR := resolveWorkingDir(backupDIR)` here.

### Five-axis review

- **Correctness** — Provider order, interval precedence, immediate interval start, cron scheduling and notification titles are preserved. The removed GitLab test was identical, and both Gitea scenarios retain their directory, count and prefix assertions.
- **Readability** — The startup sequence is easier to follow, and the Gitea helpers name the expected outcomes.
- **Architecture** — Shared job registration and title selection remove repeated branches. No new dependencies or orphaned helpers surfaced.
- **Security** — The Dockerfile quotes the release URL and retains the nonroot runtime user. The changed logging paths expose no new credentials.
- **Performance** — Dispatch still runs each selected provider once. The refactor adds no network calls.

### Verification

- `go build`, `go vet ./...` and `git diff --check main...review-head` passed. Go checks used the installed Go 1.26.5 toolchain offline.
- The sandbox denied the local listener for `TestGithubRepositoryBackupWithMockAPI`. Excluding that test and the external connectivity check in `TestGithubRepositoryBackupWithInvalidToken`, the internal package passed with 22 top-level tests passing and 15 live tests skipped.
- Docker was unavailable. I did not rerun SonarQube or golangci-lint. I skipped condition inversion because the checkout was read-only and the task did not authorize testing a modified disposable copy.

### Verdict

**Approve** — Ready to merge. The refactor simplifies shared logic, and the reduced warning count does not affect backup execution.
