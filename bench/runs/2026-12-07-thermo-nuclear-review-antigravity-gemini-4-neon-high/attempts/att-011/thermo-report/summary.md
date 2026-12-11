# Thermo Nuclear Review — `jonhadfield/soba#195`

**Range audited:** `c77f548cbd340d2e744da7c6d92a54372b4b900b..136a4850df9aec8cf8813b27ba1533d4a17bc642` (`main...review-head`)

## Findings

No actionable findings.

## Audit Summary

All four modified files in the diff were traced line-by-line against `main` for correctness regressions, breaking functionality, security vulnerabilities, devex regressions, and unintended side effects:

- **`docker/Dockerfile`**: Merges the consecutive `addgroup`/`adduser` and `apk add` `RUN` instructions (clean LF endings, no trailing spaces after line continuations), preserves the exact same seven Alpine packages in alphabetical order (`bash ca-certificates curl git git-lfs grep jq`), and double-quotes the `curl` URL around `${TAG}` so shell expansion still works while preventing word splitting or globbing.
- **`internal/backup.go`**:
  - `runProviderBackups` / `collectProviderBackupResults` / `bitbucketAPITokenDefined` / `bitbucketOAuthDefined`: Preserves exact provider credential checks, execution order (Bitbucket, Gitea, GitHub, GitLab, Azure DevOps, Sourcehut), and nil-slice handling.
  - `displayStartupConfig` and extracted helpers (`logProviderOrgs`, `logProviderBackupsToKeep`, `logProviderCompareMethod`, `logProviderBackupLFS`, and per-provider `display*StartupConfig`): Preserves all guard conditions, provider order, and exact log strings (including existing spelling/casing such as `Organistations` and `Gitlab backup LFS: true`).
  - `checkProvider` / `checkJustTokenProvider` / `checkUserAndPasswordProvider`: Preserves parameter counting, whitespace trimming, and error formatting across both `justTokenProviders` and `userAndPasswordProviders`.
  - `Run` / `logRequestTimeout` / `validateStartupConfig` / `createWorkingDir` / `scheduleBackups` / `runScheduledJob`: Preserves startup validation order, newline trimming of `GIT_BACKUP_DIR`, error wrapping, scheduler options, and assignment to the package-level `job` variable (no shadowing).
  - `checkProvidersDefined`: Computes `bitbucketAPITokenComplete` before iterating `enabledProviderAuth`, eliminating a pre-existing Go map-iteration-order non-determinism when both BitBucket API token and OAuth credentials are defined while preserving error and zero-provider behavior.
- **`internal/backup_test.go`**: Removes `TestPublicGitLabRepositoryBackup2` (a character-for-character duplicate of `TestPublicGitLabRepositoryBackup` with no external references) and extracts `dirHasEntryWithPrefix`, `assertGiteaOrgTwoOnlyBackedUp`, and `assertGiteaAllOrgsBackedUp` from `TestGiteaOrgsRepositoryBackup` with identical assertions and `resetBackups()` calls.
- **`internal/notify.go`**: Extracts the three backup status titles into constants (verified identical UTF-8 byte sequences, including existing leading variation selectors) and replaces the three identical `switch` blocks in `sendTelegramMessage`, `sendNtfy`, and `sendSlackMessage` with `backupStatusTitle`.

## Verification

- `go test -v ./internal/ -count=1` (offline with dependency cache): passed (live credential-gated tests skipped as expected; unit and mock-API tests passed).
- `go vet ./...` and `go build -o /dev/null .`: passed with no warnings or errors.
- Docker image build was not executed (Docker unavailable per execution policy); Dockerfile syntax and quoting were verified statically.
