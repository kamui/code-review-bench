## Review: soba#195, "refactor: resolve SonarQube findings"

**Verdict: Approve.** I found no regressions and nothing that must change before merge. The four items below are optional or pre-existing.

Reviewed `main...review-head`: head `136a4850df9aec8cf8813b27ba1533d4a17bc642` against merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`. The checkout was clean and on that head before and after my runs.

### Findings

**Optional:** `internal/notify.go:31-40`: `backupStatusTitle` has no test. It's now a pure function that sets the title for Telegram, ntfy and Slack, and coverage shows 0% for it. The missing test is a table test: `(1,0)` gives succeeded, `(1,1)` gives completed with errors, `(0,1)` gives failed, `(0,0)` gives failed. `collectProviderBackupResults` is also at 0% offline, but testing it would need the provider functions to be injectable, which I wouldn't add in this PR.

**FYI (pre-existing):** `internal/backup.go:276-279`: `displayBitBucketStartupConfig` returns early unless `BITBUCKET_EMAIL` is set. OAuth2 users configure `BITBUCKET_USER`, `BITBUCKET_KEY` and `BITBUCKET_SECRET` (`docs/providers.md:55-57`), so with only those set they get no BitBucket settings in the startup log. The base does the same. The new `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` pair would be a natural guard in a follow-up, though it is stricter than today's email-only check.

**Nit (pre-existing):** `internal/backup_test.go:625-635`: each `switch` case in `TestGiteaOrgsRepositoryBackup` calls `resetBackups()`, and the loop body calls it again right after the `switch`. Since this function is being simplified anyway, you can delete the two calls inside the cases.

**Nit (pre-existing):** `internal/backup.go:205`: the log message says "Organistations". The text now lives in one place, `logProviderOrgs`, so it's a one-word fix. Make it separately, since this PR promises unchanged log output.

### Five axes
- **Correctness:** behaviour is preserved on the paths I checked.
  - Provider run order is unchanged.
  - The `Run()` steps happen in the same order, and the trimmed backup directory still reaches working-directory creation.
  - The scheduled job is still assigned to the global `job`.
  - The three notification titles are byte-identical, including the invisible U+FE0F characters.
  - The removed `TestPublicGitLabRepositoryBackup2` had the same body as the test that remains.
  - The new Gitea assertion helpers check the same things as the old inline code.
  - `checkProvidersDefined` can no longer count BitBucket twice depending on map order. The count is only compared with zero, so you can't observe the difference.
- **Readability:** the extracted helpers are clearly named and remove real nesting and repetition.
- **Architecture:** the helpers stay in their owning files, and I saw no orphaned code. The diff is about 600 changed lines, but it is one mechanical refactor.
- **Security:** I found no new exposure. No dependencies changed, and the new log helpers print the same settings as before, with no credentials.
- **Performance:** no meaningful change.

### Verification
- `go build ./...` and `go vet ./...` pass.
- `go test ./... -count=1` with coverage passes, with 37.1% statement coverage in `internal`. Live provider tests skip without credentials.
- Coverage shows 0% for `collectProviderBackupResults`, `backupStatusTitle`, `createWorkingDir`, `scheduleBackups` and `runScheduledJob`. The passing suite says little about those, so I checked them by reading.
- I compared base and head in scratch copies under the work directory, using 20,000 seeded random environment configurations. `displayStartupConfig` output and `checkProvidersDefined` results (error lines sorted) were identical. This did not cover `_FILE` variables, `Run()`, scheduling, backups or notifications.

### Not verified
- **Condition-inversion experiment:** not performed. The run policy doesn't explicitly permit mutating and testing a disposable copy, and it limits how often a package's tests run. I can't say whether the suite would catch an inverted condition.
- **Lint:** `golangci-lint` isn't installed here, so the "0 issues" claim is unchecked.
- **SonarQube:** I couldn't check that all 13 findings are resolved.
- **Dockerfile:** Docker is unavailable, so I only read it. The merged `RUN` and quoted `${TAG}` look equivalent.
- **Go version:** I ran Go 1.26.5, while the lint workflow pins 1.25.1.
