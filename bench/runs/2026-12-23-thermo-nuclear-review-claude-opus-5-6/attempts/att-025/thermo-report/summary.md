# Thermo-nuclear review: `jonhadfield/soba#195`

Range `c77f548c..136a4850` (4 files). The PR describes itself as a behaviour-preserving refactor.

No actionable findings.

## What was checked

- **Startup config output and provider validation (`internal/backup.go`).** I compared `displayStartupConfig` and `checkProvidersDefined` between the merge-base and the head, using exported copies outside the clone. Across 20,000 randomised environments (credentials unset, empty, blank, set, or read from `_FILE`, plus organisation, compare, LFS, retention and access-level settings) the message text was identical. Validation errors were compared after sorting their lines, because map iteration makes their order vary in both versions. Log file/line prefixes were not compared; they now point at the new helpers.
- **BitBucket counting.** `checkProvidersDefined` now works out whether the API token is complete before looping over the provider map. The old result could depend on map order, counting one or two. Callers only see whether the count is zero, so this does not change the outcome.
- **Provider dispatch.** `collectProviderBackupResults` keeps the original order (BitBucket, Gitea, GitHub, GitLab, Azure DevOps, Sourcehut) and the same gating variables. Results still reach `getBackupsStats` and `notify` in the same form.
- **`Run` decomposition.** Checks, early returns and error wrapping happen in the original order. `runScheduledJob` assigns the package-level `job` (it does not shadow it) before `s.Start()`. This matters because `execProviderBackups` calls `os.Exit(1)` on failure when `job` is nil. The interval and cron branches keep their original job options.
- **Notifications (`internal/notify.go`).** The title literals are byte-identical to the originals, including the invisible variation selectors. `backupStatusTitle` has the same three cases for Telegram, ntfy and Slack.
- **Tests (`internal/backup_test.go`).** The body of the removed `TestPublicGitLabRepositoryBackup2` was identical to `TestPublicGitLabRepositoryBackup`, which remains. The Gitea assertion helpers make the same checks as before.
- **Dockerfile.** The package set, user creation and ordering before `USER nonroot` are unchanged. `${TAG}` still expands inside double quotes, and the release workflow and Makefile still pass it as a build argument.
- **Security and developer experience.** No environment variable, secret source, port, dependency or feature gate changes.

## Verification limits

`go vet ./...` and `go test ./internal/ -count=1` pass on the head. Live provider backup tests skip without credentials, so provider dispatch and the scheduled-run path were checked by reading, not by running them. Docker was unavailable, so the image was not built.
