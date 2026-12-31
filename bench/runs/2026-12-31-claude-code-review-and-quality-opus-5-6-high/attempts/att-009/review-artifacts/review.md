## Review: refactor: resolve SonarQube findings (`jonhadfield/soba#195`)

**Verdict: Approve.** I found no regressions and nothing that must change before merge. The PR does what it says: it splits up the long functions and keeps behaviour the same. The main weakness is that much of the moved code has no test that runs without provider credentials.

**Reviewed ref:** `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`, against `main` at `c77f548cbd340d2e744da7c6d92a54372b4b900b`. The checkout was clean before and after.

### Findings

#### Suggestions

1. **Consider:** `internal/notify.go:31-40`: `backupStatusTitle` is now the only source of the Telegram, ntfy and Slack titles, and no test runs it (0% coverage). Previously a wrong branch affected one channel. Now it would mislabel all three, for example by announcing "succeeded" on a partial failure. It is also now a pure function, so it is cheap to test. Add a table test for `(1,0)`, `(1,1)`, `(0,1)` and `(0,0)`. The same gap applies to `collectProviderBackupResults` (`internal/backup.go:97`), `scheduleBackups` (`:491`) and `runScheduledJob` (`:525`), all at 0% without provider credentials.

2. **Consider:** `internal/backup.go:475-478`: the new `createWorkingDir` repeats the body of the existing helper `resolveWorkingDir` (`internal/backup.go:140-146`). The duplication was already inline in `Run`, but this extraction is the natural place to remove it. One copy decides which directory is created and the other decides which is deleted by `cleanupWorkingDir`, so they should not be able to drift. Replace the four lines with `workingDIR := resolveWorkingDir(backupDIR)`.

3. **Consider:** `internal/backup.go:125-138`: `bitbucketAPITokenDefined` and `bitbucketOAuthDefined` remove two copies of the credential check, but a third remains in `Bitbucket()` at `internal/bitbucket.go:24-25`. If the rules diverge, the caller could select a provider that then rejects its own configuration. Use the new helpers there for `apiTokenComplete` and `oauth2Complete`.

#### Nits

4. **Nit:** `internal/backup_test.go:626-635`: both `switch` cases call `resetBackups()`, and the loop calls it again straight after. The repeat was there before, but this PR rewrote these lines. Drop the two calls inside the cases.

5. **Nit (pre-existing):** `internal/backup.go:205`: the log text says "Organistations". The refactor reduced three copies of the typo to one, so it is now a one-word fix. Leaving it out of this PR is reasonable, since the PR promises unchanged log output.

6. **Nit (pre-existing):** `docker/Dockerfile:8`: the quotes in `rm -f "/var/cache/apk/*"` stop the glob expanding, so the command removes nothing. `apk add --no-cache` already avoids leaving a cache, so the line can be deleted.

#### Already in the base, not caused by this PR

7. **FYI (pre-existing):** `internal/backup.go:351-362`: `checkJustTokenProvider` counts any non-empty parameter, and the Gitea and Sourcehut lists include the API URL. With only `GITEA_APIURL` set, validation passes, no provider runs, and soba logs "all backups failed" but exits 0. I reproduced this with the head build. The base has the same logic. A follow-up should require the token itself and correct the "(0 or 1)" comment on `checkProvider` (`:322-323`), because these providers can return 2.

8. **FYI (pre-existing):** `internal/backup.go:444`: `validateStartupConfig` reads `GIT_BACKUP_DIR` with `os.LookupEnv`, while `displayStartupConfig` (`:191`) and `runProviderBackups` (`:41`) use `GetEnvOrFile`. With only `GIT_BACKUP_DIR_FILE` set, soba logs the correct root backup directory and then exits with "GIT_BACKUP_DIR must be set". I reproduced this with the head build. The base has the same logic.

9. **FYI (pre-existing):** `internal/backup.go:277`: the BitBucket startup summary appears only when `BITBUCKET_EMAIL` is set, so OAuth-only users never see their BitBucket settings. The new helpers make this easy to fix: return early only when neither `bitbucketAPITokenDefined()` nor `bitbucketOAuthDefined()` is true.

### Five axes

- **Correctness:** I compared each extracted function with the code it replaced.
  - Provider order, validation order, error text and scheduler options are unchanged. The `Gitlab backup LFS` label keeps its original casing.
  - The three notification titles are byte-identical, including their invisible variation selectors.
  - `checkProvidersDefined` now works out the BitBucket API-token state before looping over the map, so its count no longer depends on map order. The result is the same, because the count is only compared with zero.
  - The deleted GitLab test was an exact duplicate.
- **Readability:** Better. `Run` now reads as a short sequence of steps, and early returns replace deep nesting.
- **Architecture:** The shared `logProvider*` helpers, the provider table and `runScheduledJob` remove real duplication. Findings 2 and 3 are the copies that remain.
- **Security:** No new exposure found. Quoting `${TAG}` in the Dockerfile is a small improvement.
- **Performance:** No meaningful change.

### Verification

- **Build and vet:** `go build` and `go vet ./...` pass.
- **Tests:** `go test ./internal/ -count=1` passes with 24 top-level tests passed and 15 skipped. The skipped tests need live provider access and include the rewritten `TestGiteaOrgsRepositoryBackup`, so its new assertion helpers were checked by reading only. Statement coverage was 37.1%.
- **Manual probes:** I ran the built binary twice, offline, with scratch directories outside the clone, to confirm findings 7 and 8.
- **Not done:**
  - The condition inversion experiment, because the task does not explicitly permit testing a modified copy. For the functions at 0% coverage in finding 1, no test that ran could have caught an inverted condition.
  - The Docker build, because Docker is unavailable. The Dockerfile was checked by reading only.
  - The author's `golangci-lint` result, which I did not reproduce.

### Merge recommendation

- [x] **Approve**: ready to merge
- [ ] **Request changes**

Finding 1 is the most useful follow-up, and findings 2 and 3 are small enough to include here if the author wants.
