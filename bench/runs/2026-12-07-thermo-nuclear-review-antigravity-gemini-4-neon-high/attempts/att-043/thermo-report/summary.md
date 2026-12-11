# Thermo Nuclear Review — `jonhadfield/soba#195`

**Range:** `c77f548cbd340d2e744da7c6d92a54372b4b900b..136a4850df9aec8cf8813b27ba1533d4a17bc642` (`main...review-head`)
**Changed files:** `docker/Dockerfile`, `internal/backup.go`, `internal/backup_test.go`, `internal/notify.go`

## Result

No actionable findings.

## Audit Summary

All four modified files were audited line-by-line against `main` for correctness bugs, breaking functionality, devex regressions, security vulnerabilities, and unintended side effects, and verified with offline `go vet ./...` and `go test -v ./internal/ -count=1` (all non-live tests pass; live provider tests skip without credentials as expected).

- **`docker/Dockerfile`**: Merging the two consecutive `RUN` instructions (`addgroup`/`adduser` and `apk add`) preserves execution order and layer hygiene. The `apk add` package list contains the exact same 7 packages sorted alphabetically (`bash`, `ca-certificates`, `curl`, `git`, `git-lfs`, `grep`, `jq`). Double-quoting `"https://github.com/jonhadfield/soba/releases/download/${TAG}/soba_linux_amd64.tar.gz"` still expands `ARG TAG` under `/bin/sh` while preventing word splitting and globbing. No trailing whitespace or line-continuation errors were introduced.
- **`internal/backup.go`**:
  - `runProviderBackups` → `collectProviderBackupResults`, `bitbucketAPITokenDefined`, `bitbucketOAuthDefined`: preserves exact provider ordering, credential checks, and `nil`-slice semantics when no providers run. Short-circuiting `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` avoids unnecessary reads of OAuth env/files when API token auth is complete.
  - `displayStartupConfig` → per-provider helpers and `logProviderOrgs`, `logProviderBackupsToKeep`, `logProviderCompareMethod`, `logProviderBackupLFS`: preserves exact guard conditions (exact De Morgan inversions), provider order, environment variable lookups, and log messages verbatim (including existing spellings such as `"Organistations"` and `"Gitlab"`).
  - `checkProvider` → `checkJustTokenProvider`, `checkUserAndPasswordProvider`: preserves exact counting and error-accumulation behavior for both token-only and user/password providers.
  - `Run` → `logRequestTimeout`, `validateStartupConfig`, `createWorkingDir`, `scheduleBackups`, `runScheduledJob`: preserves exact execution order, error wrapping/formatting, and `gocron` job options. Critically, `runScheduledJob` declares `var err error` and assigns `job, err = s.NewJob(...)` without shadowing the package-level `job` variable, so `execProviderBackups` and `runProviderBackups` continue to observe the active scheduled job correctly.
  - `checkProvidersDefined`: hoisting `bitbucketAPITokenComplete := bitbucketAPITokenDefined()` before ranging over the `enabledProviderAuth` map preserves external behavior while eliminating map-iteration-order sensitivity when both BitBucket auth methods are configured.
- **`internal/backup_test.go`**:
  - Removing `TestPublicGitLabRepositoryBackup2` eliminates an exact line-for-line duplicate of `TestPublicGitLabRepositoryBackup` with no external references.
  - Extracting `dirHasEntryWithPrefix`, `assertGiteaOrgTwoOnlyBackedUp`, and `assertGiteaAllOrgsBackedUp` from `TestGiteaOrgsRepositoryBackup` preserves every directory, length, and filename-prefix assertion and marks assertion helpers with `t.Helper()`.
- **`internal/notify.go`**:
  - Extracting `titleBackupsSucceeded`, `titleBackupsErrors`, `titleBackupsFailed`, and `backupStatusTitle(succeeded, failed)` preserves the exact UTF-8 byte sequences (verified codepoint-for-codepoint, including leading variation selectors) and identical `switch` precedence and argument ordering across `sendTelegramMessage`, `sendNtfy`, and `sendSlackMessage`.
