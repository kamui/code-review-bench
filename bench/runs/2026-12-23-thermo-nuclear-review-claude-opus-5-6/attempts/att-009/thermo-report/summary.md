# Thermo Nuclear Review — jonhadfield/soba#195

Range: `c77f548cbd340d2e744da7c6d92a54372b4b900b..136a4850df9aec8cf8813b27ba1533d4a17bc642` (4 files)

No actionable findings.

The pull request claims to be a behaviour-preserving refactor. I tried to disprove that for each changed file and could not.

## What was checked

**Startup logging (`internal/backup.go`, `displayStartupConfig` and helpers).** Each provider keeps its original gate, line order and label, including the existing "Gitlab backup LFS" spelling and the "Organistations" typo. BitBucket's comparison moved from `strings.ToLower(x) == "refs"` to `strings.EqualFold`; these agree for any realistic value, and the line is only informational.

**Provider dispatch (`collectProviderBackupResults`).** The order is still BitBucket, Gitea, GitHub, GitLab, Azure DevOps, Sourcehut, with the same "exists and non-empty" test for each. Azure DevOps is still gated on the username alone, as before.

**Credential validation (`checkProvider`, `checkProvidersDefined`).** Counts and error text are preserved. The BitBucket API-token check now runs before the map iteration rather than inside it. That removes a dependence on Go's random map order. It cannot change the outcome, because the count is only compared with zero.

**`Run` and scheduling.** The order of checks and early returns is unchanged: git lookup, config display, timeout, backup directory, GitHub orgs/token, directory stat, providers, working directory, scheduler. `runScheduledJob` assigns the package-level `job` rather than shadowing it. This matters because `execProviderBackups` uses `job == nil` to decide whether a failed one-shot run exits non-zero. The interval job keeps its immediate start, the cron job still has none, and both keep singleton mode.

**Notifications (`internal/notify.go`).** The three title constants match all nine original literals by code point, including the invisible leading U+FE0F in two of them. The switch conditions are the same for Telegram, ntfy and Slack.

**Tests (`internal/backup_test.go`).** The body of the removed `TestPublicGitLabRepositoryBackup2` hashes identically to `TestPublicGitLabRepositoryBackup`. The extracted Gitea helpers make every assertion the inline code made.

**Dockerfile.** The package set is the same, `ARG TAG` still precedes its use, the user is still created before `USER nonroot`, and quoting `${TAG}` does not alter the URL for the tags the release workflow passes.

No feature gates, environment variable names, secret sources, ports or build steps change.

## Execution evidence

- `go vet ./...` was clean and `go test ./internal/ -count=1` passed. Fifteen live-provider tests skipped for lack of credentials.
- A differential test ran scratch copies of base and head over 20,000 seeded random environments, covering set, blank, `_FILE` and missing-file values. It compared startup log text, `checkProvider` and `checkProvidersDefined` results, and, for 500 of them, `Run()` error paths up to a rejected cron expression. With temporary paths normalised and error lines sorted for map order, output was identical in three runs of each version. An earlier run showed one mismatch, caused by both processes rewriting the same harness secret file; giving each process its own directory removed it.
- Both binaries, started with a valid cron schedule and sent SIGTERM, logged the same messages and shut down through the scheduler path. Only the source line numbers in the log prefix differ.

## Not verified by execution

- The Docker image was not built, because Docker is unavailable.
- Live provider backups and the Gitea organisation assertions were checked by reading only, because no credentials are available.
- The interval schedule and actual notification delivery were checked by reading only.
- The author's `golangci-lint` result was not reproduced, because the tool is not installed.
