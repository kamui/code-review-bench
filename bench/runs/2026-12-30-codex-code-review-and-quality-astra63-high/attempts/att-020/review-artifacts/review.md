## Review — jonhadfield/soba#195, refactor: resolve SonarQube findings

### Context

Reviewed all four files in `main...review-head` against the stated goal of simplifying backup orchestration, tests, notifications and the Dockerfile while preserving behavior. The merge-base was `c77f548cbd340d2e744da7c6d92a54372b4b900b`. Before and after testing, `git status --short` was empty and `HEAD` matched `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`.

### Findings

**FYI** `internal/backup.go:101` — **One fewer Bitbucket warning per run.** With complete API credentials and a missing `BITBUCKET_SECRET_FILE`, `||` now skips the OAuth lookup during dispatch. Validation and `Bitbucket` still report the missing file, so authentication is unchanged, but the PR’s claim of identical log output is too broad. Keep the short circuit and mention the reduced warning count in the PR description.

**FYI** `internal/backup.go:351–361` — **Pre-existing validation gap.** With only `GITEA_APIURL` or `SOURCEHUT_APIURL` configured, validation counts the URL as a credential. Dispatch requires a token, so no provider runs and a one-shot backup exits successfully with zero results. `main` already counted parameters this way. In a separate fix, require the corresponding token before counting the provider and add URL-only validation tests.

**Optional:** `internal/backup.go:474–478` — **Reuse `resolveWorkingDir`.** The extracted `createWorkingDir` carries forward a second copy of the path selection rule that cleanup uses at line 52. The two paths could diverge if the default changes. Replace the lookup and fallback with `workingDIR := resolveWorkingDir(backupDIR)`.

### Five-axis assessment

| Axis | Assessment |
| --- | --- |
| Correctness | Provider order, interval precedence, immediate interval start and cron timing are preserved. All three notification channels retain the same titles, including failure for zero successes and zero failures. |
| Readability | The Gitea helpers retain the directory, count and prefix assertions. The removed GitLab test duplicated the remaining test. |
| Architecture | Shared job registration and title selection remove duplicate branches. No new dependencies or orphaned helpers were found. |
| Security | The Dockerfile quotes the release URL and retains the same packages and nonroot runtime user. The Go changes introduce no new credential logging. |
| Performance | Dispatch still runs each configured provider once. The fixed provider list adds no network calls or unbounded work. |

### Verification

- `git diff --check main...review-head` passed. With local Go 1.26.5, `go test . -vet=all -count=1` passed for the root package, which has no tests.
- `go test ./internal/ -count=1 -v` stopped when the sandbox denied the loopback socket for `TestGithubRepositoryBackupWithMockAPI`. Excluding only that test, **22 passed and 16 skipped**. The filtered run covered 37.1% of statements. Provider dispatch, scheduling and title selection were reviewed by inspection.
- Live provider tests and a Docker build were unavailable. I did not independently verify the author’s standalone build, full vet and lint runs, or SonarQube results. I skipped condition inversion because the execution policy did not authorize testing a modified disposable copy.

### Verdict

**Approve** — Ready to merge. The refactor removes duplication without a blocking regression. The URL-only validation issue predates this change.
