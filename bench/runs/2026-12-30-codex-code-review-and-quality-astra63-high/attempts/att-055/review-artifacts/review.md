## Review: jonhadfield/soba#195 — refactor: resolve SonarQube findings

### Context

Reviewed `main...review-head` against the goal of simplifying backup orchestration, tests, notifications and Docker setup while preserving behavior and logs.

### Findings

**FYI** `internal/backup.go:101` — **Bitbucket logs one fewer warning per run.** With valid API credentials, `||` skips the OAuth lookups. If `BITBUCKET_SECRET` is unset and `BITBUCKET_SECRET_FILE` points to a missing file, the warning before `backing up BitBucket repos` disappears. `Bitbucket` still reads the file and logs the error afterward (`internal/bitbucket.go:19–21`). Authentication is unchanged. Qualify the PR’s log-parity claim, or evaluate both predicates before combining them if exact warning order and count matter.

**FYI** `internal/backup.go:348–364` — **Pre-existing — a URL alone can pass provider validation.** With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, the validator counts the URL, but dispatch requires a token (`internal/backup.go:105–120`). A one-shot run can therefore back up nothing and exit successfully because the empty result has zero failures. `main` has the same mismatch. In a separate fix, require the corresponding token before counting the provider and test both URL-only configurations.

**Optional:** `internal/backup.go:473–478` — **Pre-existing — reuse `resolveWorkingDir`.** `createWorkingDir` repeats the override and default logic used by cleanup. Maintaining both copies risks creating and cleaning different paths after a future change. Replace the branch with `workingDIR := resolveWorkingDir(backupDIR)`.

**Optional:** `internal/notify.go:31–40` — **Cover the shared notification titles.** The offline coverage profile shows no calls to `backupStatusTitle`. All three channels now depend on this switch, including its fallback to the failure title when both counts are zero. Add a table test asserting the exact titles for `(1, 0)`, `(1, 1)`, `(0, 1)` and `(0, 0)`.

### Five-axis assessment

- **Correctness** — Provider order, interval precedence, immediate interval start, cron timing and notification titles are preserved. The removed GitLab test was identical to the retained one. The Gitea helpers retain the directory, count and prefix assertions.
- **Readability** — Early returns and named startup steps make the error paths easier to follow. No newly orphaned helpers surfaced.
- **Architecture** — The provider loop, shared job registration and title selection remove repeated branches. No dependencies changed.
- **Security** — The Dockerfile quotes the release URL and retains the nonroot runtime user. The refactor introduces no new credential logging.
- **Performance** — Provider calls remain sequential with no added network requests. The extra scans in the Gitea assertions cover two entries.

### Verification

- Verified an empty `git status --short` and `HEAD` at `review-head` (`136a4850df9aec8cf8813b27ba1533d4a17bc642`) before and after testing. The merge-base matched `c77f548cbd340d2e744da7c6d92a54372b4b900b`.
- `git diff --check main...review-head`, `go build` and `go vet ./...` passed. I used the installed Go 1.26.5 toolchain offline because the default launcher could not install Go 1.25.1.
- The sandbox denied the loopback listener in `TestGithubRepositoryBackupWithMockAPI`. With that test excluded, 22 top-level tests passed and 16 live-provider tests skipped. The offline run did not exercise provider dispatch or scheduled jobs.
- Docker was unavailable. I did not rerun SonarQube or golangci-lint. I skipped condition inversion because the checkout was read-only and the execution policy did not explicitly permit testing a disposable copy.

### Verdict

**Approve** — Ready to merge. The refactor removes duplicated logic. The reduced Bitbucket warning count is nonblocking, and the URL-only validation issue predates this PR.
