# Thermo Nuclear Review — `jonhadfield/soba#195`

**Range reviewed:** `c77f548cbd340d2e744da7c6d92a54372b4b900b..136a4850df9aec8cf8813b27ba1533d4a17bc642` (`main...review-head`)

No actionable findings.

## Audit Summary

All four modified files in the pull request were audited line by line for correctness regressions, subtle cross-function side effects, security issues, devex regressions, and behavior drift:

- **`internal/backup.go`**:
  - `runProviderBackups` → `collectProviderBackupResults`, `bitbucketAPITokenDefined`, and `bitbucketOAuthDefined`: preserves the exact set of environment/file variables checked, the exact provider execution order (`Bitbucket`, `Gitea`, `GitHub`, `Gitlab`, `AzureDevOps`, `Sourcehut`), and nil-slice result semantics. Short-circuiting `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` avoids unnecessary reads of unused OAuth files when API token credentials are complete.
  - `displayStartupConfig` → per-provider helpers and shared `logProviderOrgs`, `logProviderBackupsToKeep`, `logProviderCompareMethod`, and `logProviderBackupLFS`: preserves every provider guard, environment variable key, default value, and log string (including pre-existing capitalization/spelling).
  - `checkProvider` → `checkJustTokenProvider` and `checkUserAndPasswordProvider`: preserves provider credential counting, whitespace trimming, and partial-configuration error formatting.
  - `Run` → `logRequestTimeout`, `validateStartupConfig`, `createWorkingDir`, `scheduleBackups`, and `runScheduledJob`: preserves startup validation order, error messages/wrapping, trimmed `backupDIR` propagation, and assignment of the package-level `job` variable (used by `execProviderBackups` and `runProviderBackups`) without shadowing.
  - `checkProvidersDefined`: hoisting `bitbucketAPITokenDefined()` before the map loop removes pre-existing Go map-iteration-order nondeterminism in `count` when both BitBucket auth methods are configured, while preserving identical pass/fail return behavior.
- **`internal/notify.go`**:
  - Extracted `titleBackupsSucceeded`, `titleBackupsErrors`, `titleBackupsFailed`, and `backupStatusTitle(succeeded, failed int)` match the prior inline literals byte-for-byte (including UTF-8 variation selectors) and preserve identical `switch` conditions across `sendTelegramMessage`, `sendNtfy`, and `sendSlackMessage`.
- **`internal/backup_test.go`**:
  - Removal of `TestPublicGitLabRepositoryBackup2` eliminates an exact character-for-character duplicate of `TestPublicGitLabRepositoryBackup` with no external references.
  - Extraction of `dirHasEntryWithPrefix`, `assertGiteaOrgTwoOnlyBackedUp`, and `assertGiteaAllOrgsBackedUp` (properly marked with `t.Helper()`) preserves every assertion and `resetBackups()` call in `TestGiteaOrgsRepositoryBackup`.
- **`docker/Dockerfile`**:
  - Merging the two consecutive `RUN` instructions (`addgroup`/`adduser` and `apk add`), sorting the 7 identical `apk` packages alphabetically, and double-quoting `"https://github.com/jonhadfield/soba/releases/download/${TAG}/soba_linux_amd64.tar.gz"` preserves `${TAG}` expansion in POSIX `sh` while preventing word-splitting/globbing.

## Verification

- `go vet ./...`: passed (0 issues).
- `go build -o /dev/null .`: passed.
- `go test ./internal/ -v -count=1`: passed (`ok github.com/jonhadfield/soba/internal`; offline unit and mocked GitHub integration tests passed, credential-gated live provider tests skipped as expected).
- `git diff --check main...review-head` and `git status --short`: clean.
