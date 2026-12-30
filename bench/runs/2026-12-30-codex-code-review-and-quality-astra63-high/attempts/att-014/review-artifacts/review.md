## Review: jonhadfield/soba#195 — Refactor to resolve SonarQube findings

### Context

Reviewed `main...review-head` for behavior and log parity across the backup flow, notifications, tests and Dockerfile. No blocking regression found.

### Findings

**FYI** `internal/backup.go:101` — Bitbucket emits one fewer warning per backup. With complete API credentials and a missing `BITBUCKET_SECRET_FILE` target, `||` now skips the OAuth lookup during dispatch. Startup validation and `Bitbucket` still read the file, so a one-shot run logs the warning twice instead of three times. Authentication is unchanged. Qualify the PR’s unchanged-log claim, or evaluate both helpers before `||` if exact parity matters.

**FYI** `internal/backup.go:351–360` — A URL alone can pass provider validation. This predates the PR. With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, validation counts the URL but dispatch requires the token. No provider runs, so the one-shot command logs “all backups failed” and exits successfully. The same mismatch exists on `main` at lines 325–336 and 82–100. In a separate fix, require the corresponding token before counting the provider and add URL-only validation tests.

**Optional:** `internal/backup.go:475–478` — Reuse the working-directory resolver. The extracted `createWorkingDir` retains a second copy of the override and default rules used by cleanup. Changing one copy could make creation and cleanup select different directories. Replace the local selection block with `workingDIR := resolveWorkingDir(backupDIR)`.

**Optional:** `internal/notify.go:31–40` — Test the shared notification titles. Telegram, ntfy and Slack now depend on one switch. The offline coverage run reached none of its branches, and the existing statistics tests only check counts. Add a table test for success, mixed results, failure and `(0, 0)`, which currently selects the failure title.

### Five-axis assessment

- **Correctness** — Provider order, interval precedence over cron, immediate interval startup and notification titles are preserved. The removed GitLab test was an exact duplicate. Gitea still checks the same directories, counts and repository prefixes.
- **Readability** — Provider-specific startup helpers make the logging order easy to follow. All new helpers have callers.
- **Architecture** — The provider loop and shared job registration remove repeated branches. No dependencies changed.
- **Security** — The Dockerfile quotes the release URL and retains the nonroot runtime user. I found no new credential exposure.
- **Performance** — Dispatch still runs each configured provider once. The refactor adds no network calls or unbounded work.

### Verification

- Confirmed a clean `git status --short` and `HEAD` at `review-head` (`136a4850df9aec8cf8813b27ba1533d4a17bc642`) before and after verification. The merge base matched `c77f548cbd340d2e744da7c6d92a54372b4b900b`.
- `go build`, `go vet ./...` and `git diff --check main...review-head` passed. I used the installed Go 1.26.5 toolchain offline.
- `go test ./internal/ -count=1 -v` stopped when the sandbox denied a local listener for `TestGithubRepositoryBackupWithMockAPI`. Excluding only that test, 22 top-level tests passed and 16 live tests skipped. Statement coverage was 37.1%. Provider dispatch and scheduling were unexecuted.
- Docker and provider credentials were unavailable. I did not rerun SonarQube or golangci-lint. I skipped condition inversion because the checkout was read-only and the policy did not authorize testing a modified disposable copy.

### Verdict

**Approve** — Ready to merge. The refactor simplifies orchestration, and the change in duplicate warning count does not affect backup execution.
