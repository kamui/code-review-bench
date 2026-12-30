## Review: jonhadfield/soba#195 — refactor: resolve SonarQube findings

### Context

Reviewed `main...review-head` from `c77f548cbd340d2e744da7c6d92a54372b4b900b` to `136a4850df9aec8cf8813b27ba1533d4a17bc642`. The PR aims to simplify backup orchestration, notifications, tests and the Dockerfile while preserving behavior and logs.

### Findings

**Optional:** `internal/backup.go:351–361` — **Pre-existing provider validation gap**. With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured for providers, `checkJustTokenProvider` counts the URL as a credential. Dispatch at lines 105–120 requires a token, so a one-shot run can back up nothing and exit successfully with zero failures. In a separate fix, count a provider only when its token is present and add URL-only cases to `TestCheckProvidersFailureWhenNoneDefined`.

**FYI** `internal/backup.go:101` — **One fewer Bitbucket warning per run**. With a valid API token and email, `||` now skips the OAuth lookup. If `BITBUCKET_SECRET_FILE` points to a missing file and `BITBUCKET_SECRET` is unset, `Bitbucket` still logs the warning, but the duplicate before dispatch disappears. Authentication is unchanged. Qualify the PR’s log-parity claim to mention the reduced warning count.

**Optional:** `internal/backup.go:474–478` — **Reuse the working-directory resolver**. The extracted `createWorkingDir` retains the old copy of the path selection logic. Cleanup already uses `resolveWorkingDir` at line 52, so a future change to the default could make creation and cleanup target different paths. Replace the lookup and fallback with `workingDIR := resolveWorkingDir(backupDIR)`.

**Optional:** `internal/notify.go:31–40` — **Test the shared notification titles**. The offline run never reached `backupStatusTitle`. The webhook tests check JSON, while Telegram, ntfy and Slack now share this decision. A mistaken success title for mixed results would affect all three. Add a table test asserting the exact titles for `(succeeded, failed)` values `(1, 0)`, `(1, 1)`, `(0, 1)` and `(0, 0)`. The last case currently uses the failure title.

### Five-axis assessment

- **Correctness** — Provider order, interval precedence over cron, immediate interval startup and notification titles are preserved. The removed GitLab test was identical to the retained test. The Gitea helpers retain the directory, count and prefix checks.
- **Readability** — Guard clauses make startup settings easier to follow. The provider table makes execution order explicit.
- **Architecture** — Both schedule types now share job registration and shutdown. All new helpers have callers.
- **Security** — The Dockerfile quotes the release URL and retains the nonroot runtime user. I found no new credential exposure or dependency changes.
- **Performance** — Dispatch still runs each selected provider once. The refactor adds no network calls or unbounded work.

### Verification

- Confirmed a clean `review-head` with `git status --short` and `git rev-parse HEAD` before and after verification. `git diff --check main...review-head`, the Go build and `go vet ./...` passed with the installed Go 1.26.5 toolchain.
- The full `internal` test run stopped when the sandbox denied a loopback listener for `TestGithubRepositoryBackupWithMockAPI`. Excluding only that test, 22 tests passed and 16 live tests skipped. Statement coverage was 37.1%.
- Docker and live provider checks were unavailable. I did not rerun SonarQube or golangci-lint. I skipped condition inversion because the checkout was read-only and the execution policy did not authorize testing a modified disposable copy.

### Verdict

**Approve** — The refactor removes duplicated scheduling and notification logic. The reduced duplicate warning is nonblocking, and the provider validation gap predates this PR.
