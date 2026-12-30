## Review: jonhadfield/soba#195 — refactor: resolve SonarQube findings

### Verdict

**Approve** — Ready to merge. The refactor simplifies provider dispatch, scheduling and notifications. I found no blocking regression.

### Findings

**Optional** — `internal/backup.go:351–361` — **Pre-existing validation bug.** With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, `checkJustTokenProvider` counts the URL as a credential. Dispatch requires the token, so no backup runs. The empty result yields zero failures, and a one-shot run logs “all backups failed” but exits successfully. The same counting logic exists on `main`. In a follow-up, count a provider only when its required token is present and add URL-only cases to `TestCheckProvidersFailureWhenNoneDefined`.

**FYI** — `internal/backup.go:101` — **Logging difference introduced here.** With complete Bitbucket API credentials, `||` skips the OAuth file reads during collection. If `BITBUCKET_SECRET_FILE` points to a missing file, `Bitbucket` still logs the error, but the duplicate warning from collection disappears. Backup selection is unchanged.

**Optional** — `internal/backup.go:473–478` — **Pre-existing duplication.** `createWorkingDir` repeats the `GIT_WORKING_DIR` fallback already used by cleanup through `resolveWorkingDir`. Keeping two copies makes it possible for creation and cleanup to select different paths after a future change. Replace the lookup and fallback with `workingDIR := resolveWorkingDir(backupDIR)`.

### Five-axis review

- **Correctness** — Provider order, interval precedence, immediate interval start, cron scheduling and one-shot exit handling match `main`. The removed GitLab test was identical to its survivor. The Gitea helpers retain the directory, count and prefix assertions.
- **Readability** — The startup helpers separate provider-specific settings from common log formatting. All new helpers have callers.
- **Architecture** — Both scheduled paths share job registration and shutdown. Telegram, ntfy and Slack share the same title selection, including the existing failure title for zero successes and zero failures.
- **Security** — The Dockerfile quotes the release URL, retains the HTTPS restriction and runs as `nonroot`. I found no new credential exposure or dependency changes.
- **Performance** — Dispatch still runs each configured provider once in sequence. The refactor adds no network requests or unbounded loops.

### Verification

- Verified a clean `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642` before and after checks. Reviewed `main...review-head` from merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`.
- `git diff --check`, the Go build and `go vet ./internal/` passed. The build output went to the private work directory.
- The sandbox denied the mock GitHub test a local listening socket. Excluding that test and the external GitHub invalid-token check, 22 top-level internal tests passed and 15 live tests skipped. Statement coverage was 36.0%. The run did not exercise provider collection, scheduling or notification title selection.
- I reviewed the Dockerfile statically. Docker and provider credentials were unavailable. I did not rerun golangci-lint or SonarQube. I skipped condition inversion because the checkout was read-only and testing a disposable copy was not explicitly authorized.
