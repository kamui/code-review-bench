## Review: jonhadfield/soba#195 — refactor: resolve SonarQube findings

### Context

Reviewed all four files in `main...review-head` against the stated goal of simplifying the code while preserving behavior and logs. **Approve.** I found no merge-blocking regression.

### Findings

**FYI** `internal/backup.go:101` — **Bitbucket emits one fewer warning.** When API credentials are complete, `BITBUCKET_SECRET` is unset and `BITBUCKET_SECRET_FILE` names a missing file, `||` now skips the OAuth lookup during dispatch. Startup validation and `Bitbucket` still warn, so authentication is unchanged. The PR’s claim of identical log output is slightly too broad. Document the removed duplicate warning in the PR description.

**Optional:** `internal/backup.go:351–362` — **Pre-existing provider validation gap.** With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, validation counts the URL as a credential. Dispatch at lines 109–118 requires a token, so a one-shot run can back up nothing and exit successfully. The same counting logic exists on `main` at lines 325–336. In a separate fix, require the corresponding token before counting Gitea or Sourcehut and add URL-only validation tests for both.

**Optional:** `internal/backup.go:473–478` — **Reuse `resolveWorkingDir`.** The extracted `createWorkingDir` retains a pre-existing copy of the path selection used for cleanup. Changing one copy could leave creation and cleanup targeting different directories. Replace the lookup and fallback with `workingDIR := resolveWorkingDir(backupDIR)`.

**Optional:** `internal/notify.go:31–40` — **Test the shared notification title.** Telegram, ntfy and Slack now depend on one switch. The offline tests never reached it, and the webhook tests check a different payload. Add a table test for `(1, 0)`, `(1, 1)`, `(0, 1)` and `(0, 0)`, preserving the failure title for zero results.

### Five-axis review

- **Correctness** — Provider order, validation errors, interval precedence, immediate interval startup and cron scheduling are preserved. The removed GitLab test was an exact duplicate. Both Gitea cases retain their directory, count and prefix assertions.
- **Readability** — The provider table and early returns make the execution order and startup checks easier to follow. I found no newly orphaned helpers.
- **Architecture** — Shared job registration and title selection remove duplicate branches without adding dependencies. The working-directory lookup remains duplicated.
- **Security** — Quoting the release URL keeps the expanded tag in one shell argument. The package set and nonroot runtime user are unchanged. I found no new credential exposure.
- **Performance** — Dispatch still runs each selected provider once. The refactor adds no network calls or unbounded loops.

### Verification

- `git status --short` was empty before and after verification. `HEAD` matched `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`. The merge-base matched `main` at `c77f548cbd340d2e744da7c6d92a54372b4b900b`.
- `git diff --check`, the Go build and `go vet ./...` passed. I used the installed Go 1.26.5 because the launcher could not install Go 1.25.1 offline.
- The sandbox denied the local listener required by `TestGithubRepositoryBackupWithMockAPI`. Excluding that test, 22 top-level tests passed and 16 live tests skipped. Statement coverage was 37.1% for `internal`. Provider dispatch and scheduling were reviewed statically.
- Docker and live provider credentials were unavailable. I did not rerun SonarQube or `golangci-lint`. I skipped the condition inversion experiment because the checkout was read-only and the policy did not authorize testing a modified disposable copy.

### Verdict

- [x] **Approve** — Ready to merge. The shared helpers reduce duplication, and the change in warning frequency leaves the diagnostic visible.
