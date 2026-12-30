## Review: refactor: resolve SonarQube findings (#195)

### Context

Reviewed `main...review-head` at **`136a4850df9aec8cf8813b27ba1533d4a17bc642`** against merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`. The goal was to simplify backup orchestration, tests, notifications, and Docker setup while preserving behavior.

### Findings

**Optional:** `internal/backup.go:351–360` — **Pre-existing on `main`.** With a valid backup directory and only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, validation counts the URL as a credential. Dispatch at lines 109–118 requires a token, so no provider runs. The empty result yields zero failures and the one-shot process exits successfully. In a separate fix, count only providers with the credentials dispatch requires. Add URL-only tests for both providers that expect a configuration error.

**FYI** `internal/backup.go:101` — **Changed log output.** With complete Bitbucket API credentials and a missing file named by `BITBUCKET_KEY_FILE`, `||` skips the OAuth lookup that previously logged a warning before dispatch. Validation and `Bitbucket` still report the missing file, so this removes one duplicate warning per run without changing authentication. Qualify the PR’s log-parity claim to mention the reduced warning count.

**Optional:** `internal/backup.go:474–478` — **Pre-existing duplication.** The extracted `createWorkingDir` repeats the `GIT_WORKING_DIR` fallback that cleanup already gets from `resolveWorkingDir`. A future change to either copy could leave creation and cleanup targeting different paths. Use `workingDIR := resolveWorkingDir(backupDIR)` here.

**Optional:** `internal/notify.go:31–39` — **Test coverage.** The offline tests never exercised `backupStatusTitle`, which now selects the title for Telegram, ntfy, and Slack. Add a table test for success `(1, 0)`, mixed results `(1, 1)`, failure `(0, 1)`, and the existing failure title for `(0, 0)`.

### Five-axis assessment

- **Correctness** — Provider order, interval precedence over cron, immediate interval startup, and notification titles are preserved. The removed GitLab test was a duplicate. The Gitea helpers retain the directory, count, and name checks.
- **Readability** — `Run` now shows startup steps and error handling in order. The provider table replaces five repeated dispatch branches.
- **Architecture** — Scheduling and title selection each have one implementation. No new dependencies or orphaned helpers surfaced.
- **Security** — The Dockerfile quotes the release URL and retains the nonroot runtime user. I found no new credential exposure.
- **Performance** — Dispatch remains bounded and sequential, with no added provider requests.

### Verification

- `git status --short` was empty and `git rev-parse HEAD` matched the pinned `review-head` before and after testing. `git diff --check`, `go build`, and `go vet ./...` passed.
- The sandbox blocked the mock GitHub server from opening a loopback socket. Rerunning `go test ./internal/` without that test or the external GitHub connectivity test gave 22 top-level passes, 15 skips, and 36.0% statement coverage. Live provider credentials were unavailable. Provider dispatch and scheduling were reviewed statically.
- I did not run the condition inversion experiment because the checkout was read-only and the task did not authorize testing a disposable copy. Docker was unavailable. I did not independently rerun golangci-lint or SonarQube.

### Verdict

**Approve** — The refactor removes repeated decision logic. I found no merge-blocking regression.
