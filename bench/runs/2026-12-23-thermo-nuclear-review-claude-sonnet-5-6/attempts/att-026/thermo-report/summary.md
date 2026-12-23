# Thermo-nuclear review: `c77f548..136a485` (refactor: resolve SonarQube findings)

No actionable findings.

I found no bug, broken behaviour, security issue, developer-experience regression or feature-gate leak introduced by this change.

## What was traced

- **Backup dispatch (`internal/backup.go`).** `collectProviderBackupResults` keeps the provider order (Bitbucket, Gitea, GitHub, GitLab, Azure DevOps, Sourcehut), the Bitbucket "API token or OAuth" condition and the non-empty checks. Each provider's variable is still read just before that provider runs.
- **Startup config logging.** The per-provider helpers keep the gating variable, the order of lines and the message text, including the existing `Gitlab backup LFS` casing and `Organistations` spelling. The logger uses `log.Lshortfile`, so the file and line prefix on these entries changes, and lines from a shared helper now show the helper's location.
- **Credential validation.** `checkProvider` and its two helpers keep the same counting and error rules. `checkProvidersDefined` now works out the Bitbucket API token state before iterating the map. Before, the count could be 1 or 2 depending on map order when both Bitbucket methods were set. Only `count == 0` is tested, so the outcome is unchanged.
- **`Run`.** The extracted helpers keep the order of checks, the error returns, the trimmed backup directory passed to working directory creation, the scheduler options and the assignment to the global `job`.
- **Notification titles (`internal/notify.go`).** The three title literals are byte-identical between base and head, and `backupStatusTitle` has the same branch conditions as the three switches it replaces.
- **Tests (`internal/backup_test.go`).** The removed `TestPublicGitLabRepositoryBackup2` has the same body as the retained test. The Gitea organisation assertions and `resetBackups` calls are preserved.
- **Dockerfile.** The merged `RUN` installs the same package set with the same command chaining. `${TAG}` still expands inside double quotes.

## Verification

- `go vet ./...` passed.
- `go test ./internal/ -count=1` passed. Tests that need provider credentials skip.
- I ran a differential test on scratch copies of base and head with 20,000 randomised environment configurations. Output from `displayStartupConfig` (message text only, without the file and line prefix), `checkProvider` and `checkProvidersDefined` was identical.

## Not verified

- The Dockerfile was not built, because Docker is unavailable.
- The live provider backups did not run, so the refactored Gitea organisation test was checked by reading only.
- The differential test did not cover `_FILE` variables, backup dispatch or `Run` and scheduling. Those were checked by reading.
- I did not run `golangci-lint` or a SonarQube scan, so the claim that the findings are resolved is unchecked.
