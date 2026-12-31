## Review: soba #195 — refactor: resolve SonarQube findings

### Context

The PR aims to simplify backup orchestration, tests, notifications, and Docker setup while preserving behavior and logs. I found no blocking regression. One duplicate warning disappears.

### Findings

**FYI** `internal/backup.go:101` — **This PR removes a duplicate Bitbucket warning.** With complete API credentials and a missing file referenced by `BITBUCKET_SECRET_FILE`, `||` now skips the OAuth lookup during dispatch. `Bitbucket` still reads the file at `internal/bitbucket.go:21`, so each run still logs the file error. Authentication and backup selection are unchanged.

**FYI** `internal/backup.go:348–364` — **Pre-existing issue with URL-only configurations.** `checkJustTokenProvider` counts a nonempty `GITEA_APIURL` or `SOURCEHUT_APIURL` even when the corresponding token is absent. With no other provider, validation passes, dispatch skips every provider, and the one-shot run reports zero failures despite logging “all backups failed.” The same logic exists on `main`. In a follow-up, count only providers with a usable token and add URL-only cases to `TestCheckProvidersFailureWhenNoneDefined`.

**Optional:** `internal/backup.go:473–478` — **Reuse `resolveWorkingDir` in `createWorkingDir`.** The extraction retains the pre-existing copy of the `GIT_WORKING_DIR` fallback. Cleanup already uses `resolveWorkingDir` at line 52, so future changes to the default could leave creation and cleanup targeting different paths. Replace the lookup and fallback with `workingDIR := resolveWorkingDir(backupDIR)`.

### Five-axis review

- **Correctness** — Provider order, interval precedence over cron, immediate start for interval jobs, and shutdown handling are preserved. All three notification channels retain the same titles, including the failure title for zero successes and zero failures.
- **Readability** — The Gitea helpers retain both scenarios’ directory, count, and prefix checks. The removed GitLab test was identical to the retained test.
- **Architecture** — The provider table replaces five repeated branches. Job registration and status selection each have one implementation. I found no newly orphaned code.
- **Security** — The Dockerfile quotes the release URL and retains the same packages and nonroot runtime user. I found no new credential exposure or dependency changes.
- **Performance** — Dispatch still runs each selected provider once. The refactor adds no network calls or unbounded loops.

### Verification

- `git status --short` was empty before and after checks. `review-head` and `HEAD` matched `136a4850df9aec8cf8813b27ba1533d4a17bc642`. I reviewed `main...review-head` from merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`.
- `git diff --check`, the Go build, and `go vet ./...` passed.
- The sandbox denied the loopback socket required by `TestGithubRepositoryBackupWithMockAPI`. With that test excluded, 22 top-level tests passed and 16 skipped for unavailable credentials or connectivity. The filtered run covered 37.1% of statements in `internal`. I checked provider dispatch, scheduling, and notification titles against `main` by inspection because the run did not exercise them.
- Docker was unavailable. I did not independently rerun SonarQube or `golangci-lint`. I skipped condition inversion because the checkout was read-only and the task did not authorize testing a modified disposable copy.

### Verdict

**Approve** — Ready to merge. The refactor removes repeated control flow without changing which backups run. The findings are nonblocking.
