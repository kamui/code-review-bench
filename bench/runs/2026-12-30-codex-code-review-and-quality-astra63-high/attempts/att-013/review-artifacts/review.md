## Review: jonhadfield/soba#195 — refactor: resolve SonarQube findings

### Context

Reviewed `main...review-head` against the stated goal of simplifying backup orchestration, notifications, tests and Docker setup while preserving behavior. I found one minor change in Bitbucket diagnostics and no blocking regression.

### Findings

**FYI** `internal/backup.go:351–361` — Pre-existing on `main`. With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, validation counts the URL as a credential. Dispatch requires the token, so a one-shot run can back up nothing and exit successfully because the empty result has zero failures. In a separate fix, count only the token for these providers and test both URL-only configurations.

**Optional:** `internal/backup.go:101` — Logging change. With complete Bitbucket API credentials and `BITBUCKET_SECRET_FILE` pointing to a nonexistent file, `||` skips the OAuth lookup that used to log a warning before the backup banner. `Bitbucket` still reads the file and warns after the banner, so each run emits one fewer warning and uses the same credentials. Document the reduced duplicate logging in the PR description, or evaluate both helpers before `||` if exact log parity matters.

**Consider:** `internal/backup.go:473–478` — Pre-existing duplication. `createWorkingDir` repeats the `GIT_WORKING_DIR` fallback in `resolveWorkingDir` at line 140. Separate rules for creation and cleanup can drift. Use `workingDIR := resolveWorkingDir(backupDIR)` here.

**Optional:** `internal/notify.go:31–40` — Notification coverage. The offline tests never reached `backupStatusTitle`, which now determines the title for Telegram, ntfy and Slack. The existing webhook tests exercise a separate path. Add a table test for success, mixed results, failure and `(0, 0)`, which currently selects the failure title.

### Five-axis assessment

- **Correctness** — Provider order, interval precedence, immediate start for interval jobs, shutdown handling and notification titles match the base. The removed GitLab test was identical. The Gitea helpers retain the directory, count and prefix assertions.
- **Readability** — Early returns make each provider’s startup settings easier to follow. The extracted Gitea assertions name the two expected outcomes.
- **Architecture** — Shared job registration and title selection remove repeated branches. All new helpers have callers. No dependencies changed.
- **Security** — The Dockerfile keeps the same packages and nonroot user. Quoting the release URL keeps the expanded tag inside one shell argument. I found no new credential exposure.
- **Performance** — Dispatch still runs each eligible provider once, in sequence. The refactor adds no network calls or unbounded work.

### Verification

- `git status --short` was empty before and after verification. `HEAD` matched `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`. The merge-base matched `main` at `c77f548cbd340d2e744da7c6d92a54372b4b900b`.
- `git diff --check main...review-head`, the Go build with output in the private work directory, and `go vet ./...` passed.
- `go test ./internal/ -count=1 -v` stopped at `TestGithubRepositoryBackupWithMockAPI` because the sandbox denied the local listener at `internal/github_mock_test.go:44`. Excluding only that test, 22 top-level tests passed and 16 live tests skipped. Statement coverage was 37.1%. Provider dispatch and scheduling were reviewed statically.
- Docker and live credentials were unavailable. I did not rerun SonarQube or golangci-lint. I skipped condition inversion because the checkout was read-only and the task did not authorize testing a modified disposable copy.

### Verdict

**Approve** — Ready to merge. The shared helpers reduce duplication, and the change in warning frequency does not affect backup selection.
