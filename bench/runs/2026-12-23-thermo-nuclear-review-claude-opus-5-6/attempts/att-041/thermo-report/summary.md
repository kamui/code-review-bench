# Review: jonhadfield/soba#195, "refactor: resolve SonarQube findings"

Range: `c77f548cbd340d2e744da7c6d92a54372b4b900b..136a4850df9aec8cf8813b27ba1533d4a17bc642` (4 files)

No actionable findings.

The PR says it changes structure only, with behaviour and log output unchanged. I traced each extracted helper back to the code it replaced and compared the two versions by running them. I found no regression, security issue, developer-workflow break or feature-gate leak.

## What was traced

**`internal/backup.go`, provider dispatch.** `collectProviderBackupResults` keeps the original order (Bitbucket, Gitea, GitHub, GitLab, Azure DevOps, Sourcehut). Each table entry pairs the same environment variable with the same function. Every provider function returns a non-nil pointer on all paths, so the dereference is safe. With no providers, the result is still a pointer to a nil slice, so the webhook JSON is unchanged.

**`internal/backup.go`, startup config.** Each provider keeps its own set of log lines and its order. Existing spellings are preserved, including "Organistations" and "Gitlab backup LFS". Bitbucket's compare check moved from `strings.ToLower(...) ==` to `strings.EqualFold`, which is equivalent for realistic values.

**`internal/backup.go`, `Run`.** Timeout, backup directory, GitHub orgs/token, stat, provider and working-directory checks run in the original order with the same errors. `runScheduledJob` still assigns the package-level `job` rather than shadowing it. That matters because `execProviderBackups` uses `job == nil` to decide whether a failed run exits the process. Singleton mode applies to both schedules, and immediate start only to the interval schedule, as before.

**`internal/backup.go`, `checkProvidersDefined`.** The Bitbucket API-token state is now computed before the map iteration, not during it. The old count could be 1 or 2 depending on map order when both Bitbucket methods were configured. Only `count == 0` is tested, so the outcome is the same.

**`internal/notify.go`.** `backupStatusTitle` has the same branches as the three switches it replaces. The title strings are byte-identical, including the leading variation selectors.

**`internal/backup_test.go`.** The removed GitLab test was an exact duplicate of the one that remains. The Gitea assertion helpers check the same directories, entry counts and prefixes.

**`docker/Dockerfile`.** The user is still created before packages are installed, the package set is the same, and quoting `${TAG}` does not stop its expansion. The release workflow's `TAG` build argument still applies.

## Verification

- `go build ./...`, `go vet ./...` and `go test ./internal/ -count=1` pass on the head. Tests needing provider credentials skip.
- A scratch test, run on copies of the base and head outside the clone, produced byte-identical output. It covered 4,000 generated environments (including `_FILE` variables) through `displayStartupConfig`, `checkProvidersDefined` and `checkProvider`; 13 `Run` failure paths; one cron and one interval run stopped by SIGTERM; and ntfy titles for nine success/failure combinations. Log file/line prefixes were disabled and provider error lines sorted, because map order varies.

## Not verified

- The Docker image was not built, as Docker is unavailable.
- Live provider backups, including the refactored Gitea organisation test, were not run. Only Gitea dispatch was exercised, on a path that fails locally for lack of an API URL; the other providers were checked by reading only.
- `golangci-lint` was not run.
