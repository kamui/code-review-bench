## Review: jonhadfield/soba#195 — refactor: resolve SonarQube findings

**Approve.** The refactor simplifies provider dispatch, scheduling and notification titles. I found no blocking regression. One duplicate warning disappears, so the claim of unchanged log output needs a small qualification.

### Context

Reviewed all four files in `main...review-head` against merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`. Before and after verification, `git status --short` was empty and `git rev-parse HEAD` matched `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`.

### Findings

**FYI** `internal/backup_test.go:178–185` — **Pre-existing test cleanup can delete real backups.** `TestMain` calls `preflight` before any test can skip. If the shell exports an existing `GIT_BACKUP_DIR`, `removeContents` recursively deletes its contents, even for a single unit test. In a separate fix, set `GIT_BACKUP_DIR` to a fresh test-owned directory before `preflight` and restrict cleanup to that directory.

**FYI** `internal/backup.go:351–361` — **Pre-existing validation accepts an API URL alone.** With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, the URL increments `count` and the absent token is skipped. Startup passes, but dispatch at lines 109–119 runs no provider. The empty result yields zero failures, so a one-shot run exits successfully without a backup. In a separate fix, require the corresponding token before counting the provider and add URL-only validation tests for both providers.

**FYI** `internal/backup.go:101` — **This PR changes the number of Bitbucket warnings.** With complete API credentials, `||` now skips the OAuth lookup during dispatch. A missing `BITBUCKET_SECRET_FILE` produces one fewer warning per run. Startup validation and `Bitbucket()` still report the missing file, and the backup still runs. Qualify the PR’s claim of identical log output to account for the removed duplicate warning.

**Optional:** `internal/backup.go:473–478` — **Reuse `resolveWorkingDir` in `createWorkingDir`.** The extracted helper retains the existing copy of the `GIT_WORKING_DIR` fallback. Cleanup already uses `resolveWorkingDir` at line 52, so future changes to either copy could make creation and cleanup select different paths. Replace lines 474–478 with `workingDIR := resolveWorkingDir(backupDIR)`.

### Five-axis assessment

- **Correctness** — Provider order, interval precedence over cron, immediate interval startup, singleton scheduling and error propagation are preserved. The GitLab test was an exact duplicate. The Gitea helpers retain the directory, count and repository-prefix assertions.
- **Readability** — The provider table replaces five repeated branches. The startup helpers make each provider’s settings easier to check.
- **Architecture** — Telegram, ntfy and Slack share one status decision, including the existing failure title for zero successes and zero failures. All new helpers have callers.
- **Security** — The Dockerfile quotes the download URL and retains nonroot execution. The Go changes introduce no new credential logging or dependencies.
- **Performance** — Provider calls remain sequential and run at most once per provider per cycle. The Dockerfile combines setup steps without changing the package set.

### Verification

- Go 1.26.5 built the executable in the private work directory. `go vet ./...` and `git diff --check main...review-head` passed.
- `go test ./internal/ -count=1 -v` stopped when the sandbox denied the local listener for `TestGithubRepositoryBackupWithMockAPI`. With only that test excluded, 22 top-level tests passed and 16 live-provider tests skipped. I used an isolated temporary backup directory.
- Docker and provider credentials were unavailable. I did not rerun SonarQube or golangci-lint. I skipped condition inversion because the checkout was read-only and the execution policy did not authorize testing a disposable copy.

### Verdict

**Approve** — Ready to merge. Track the pre-existing test cleanup and provider validation issues separately.
