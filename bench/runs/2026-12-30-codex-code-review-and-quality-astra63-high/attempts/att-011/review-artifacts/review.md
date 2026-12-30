## Review: #195 — refactor: resolve SonarQube findings

### Context

Reviewed all four files in `main...review-head` against the goal of simplifying backup orchestration, notifications, tests and Docker setup while preserving behavior.

### Findings

**FYI** `internal/backup.go:101` — **One Bitbucket warning changes frequency.** With valid API credentials, `||` now skips the OAuth file checks during dispatch. If `BITBUCKET_SECRET` is unset and `BITBUCKET_SECRET_FILE` points to a missing file, each run emits one fewer warning than `main`. Startup validation and `Bitbucket()` still report the missing file, and the backup still runs. Qualify the PR’s unchanged-logging claim, or evaluate both helpers before combining their results if exact parity matters.

**FYI** `internal/backup.go:348–364` — **Pre-existing provider validation can accept a URL alone.** With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured for providers, `checkJustTokenProvider` counts the URL, but dispatch requires the token. A one-shot run can therefore perform no backups and exit successfully. The same logic exists on `main`. In a separate fix, count a provider only when its token is present and test both URL-only configurations.

**Optional:** `internal/backup.go:473–478` — **Reuse `resolveWorkingDir` during creation.** The extracted `createWorkingDir` retains the base’s duplicate `GIT_WORKING_DIR` fallback. Cleanup already uses `resolveWorkingDir` at line 52, so the two paths could drift. Replace the lookup and fallback with `workingDIR := resolveWorkingDir(backupDIR)`.

**Optional:** `internal/notify.go:31–40` — **Test the shared title selection.** The focused tests never reached `backupStatusTitle`, which now controls Telegram, ntfy and Slack. Add table cases for `(1, 0)`, `(1, 1)`, `(0, 1)` and `(0, 0)` to preserve the success, mixed and failure titles, including failure for zero results.

### Five-axis assessment

- **Correctness** — Provider order, interval precedence, immediate start for interval jobs, shutdown handling and notification titles are preserved. The removed GitLab test was identical. The Gitea helpers retain the directory, count and prefix assertions.
- **Readability** — `Run` now shows the startup sequence directly. The provider table removes five repeated dispatch branches.
- **Architecture** — Both schedules share job registration and all three notification channels share one title decision. No new dependencies or orphaned helpers surfaced.
- **Security** — The Docker download URL now quotes the tag expansion. The package set and nonroot runtime user are unchanged. I found no new credential exposure.
- **Performance** — Dispatch still calls each eligible provider once. The refactor adds no network requests or unbounded work.

### Verification

- Confirmed clean `git status --short` before and after testing at `review-head` (`136a4850df9aec8cf8813b27ba1533d4a17bc642`). The merge-base matched `c77f548cbd340d2e744da7c6d92a54372b4b900b`. `git diff --check` passed.
- With Go 1.26.5 and `-vet=all`, the root package compiled and 22 internal tests passed, with 15 live tests skipped. The sandbox denied the GitHub mock server a local socket, so the passing run excluded that test and the external GitHub connectivity test. Coverage was 36.0% of internal statements. Dispatch and scheduling were reviewed statically.
- The author reported a successful build, vet, lint and full suite. I did not independently verify the standalone build, full suite, lint, SonarQube or Docker image. I skipped condition inversion because the checkout was read-only and testing a modified disposable copy was not authorized.

### Verdict

**Approve** — The refactor removes repeated control flow without a blocking regression. The reduced warning count does not affect backup execution.
