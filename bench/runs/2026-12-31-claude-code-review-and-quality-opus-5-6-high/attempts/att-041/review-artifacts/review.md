## Review: `jonhadfield/soba#195` — refactor: resolve SonarQube findings

**Verdict: Approve.** I found no regressions and nothing that must change before merge. There are two optional suggestions, one nit, and four FYI notes on problems that already exist in the base.

**Reviewed ref:** `136a4850df9aec8cf8813b27ba1533d4a17bc642` (`review-head`) against merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b` (`main`). The checkout was clean before and after testing.

### Findings

1. **Optional:** `internal/backup.go:475-478` — `createWorkingDir` re-implements `resolveWorkingDir`. The new helper repeats the `GIT_WORKING_DIR`-or-`<backupDir>/.working` rule that `resolveWorkingDir` (`internal/backup.go:140`) already owns. The duplication was inline in `Run` at the base, but this change gives it its own named function. The two must agree: one picks the directory created at startup, the other the directory cleaned up after each run. Replace the four lines with `workingDIR := resolveWorkingDir(backupDIR)`.

2. **Optional:** `internal/notify.go:31-40` — add a table test for `backupStatusTitle`. One function now decides the title for Telegram, ntfy and Slack, and no test executes it (0% in the offline coverage run), so an inverted condition here would stay green. It is now a pure function, so the missing cases are cheap: `(1,0)` → succeeded, `(1,1)` → completed with errors, `(0,1)` and `(0,0)` → failed.

3. **Nit:** `internal/backup_test.go:629,632` — both `switch` cases call `resetBackups()`, and line 635 calls it again straight afterwards. The redundancy predates this change, but it is easy to see now that the cases are two lines long. Drop the two calls inside the cases.

4. **FYI (pre-existing):** `internal/backup.go:444` — `GIT_BACKUP_DIR_FILE` is accepted in two places and rejected in a third. `displayStartupConfig` and `runProviderBackups` read the backup directory with `GetEnvOrFile`, but `validateStartupConfig` uses `os.LookupEnv`. With only the `_FILE` form set, soba logs `root backup directory: …` and then exits with `environment variable GIT_BACKUP_DIR must be set`. The base behaves the same way. Using `GetEnvOrFile` here would fix it in a follow-up.

5. **FYI (pre-existing):** `internal/backup.go:211,219` — the startup log can report settings that are not in effect. These helpers read the compare method and retention with `GetEnvOrFile`, while the providers use plain `os.Getenv` (for example `internal/github.go:34` and `getEnvIntDefault` at `internal/backup.go:611`). With `GITHUB_COMPARE_FILE` pointing at a file containing `refs`, startup logs `GitHub compare method: refs` but the backup uses `clone`. The base has the same mismatch. Pick one lookup for both sides in a follow-up.

6. **FYI (pre-existing):** `internal/backup.go:277` — BitBucket users on OAuth2 get no startup config lines, because the guard checks only `BITBUCKET_EMAIL`. The base has the same guard. The new `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` predicates make this a one-line follow-up, but it changes log output, so it is right to leave it out of this refactor.

7. **FYI (pre-existing):** `docker/Dockerfile:8` — `rm -f "/var/cache/apk/*"` does nothing. The quotes stop the glob expanding, and `-f` hides the miss. `apk add --no-cache` already leaves no package cache, so the line can simply be deleted.

### Is behaviour unchanged?

Yes, apart from two small logging differences. I compared each extracted function with its base version:

- **Provider dispatch:** the order (BitBucket, Gitea, GitHub, GitLab, Azure DevOps, Sourcehut) and the credential checks are the same.
- **Startup and scheduling:** `Run` keeps the same validation order and error text. `runScheduledJob` still assigns the package-level `job` before `s.Start()`, which `execProviderBackups` relies on to decide whether to exit non-zero.
- **`checkProvidersDefined`:** the BitBucket count used to depend on map iteration order and no longer does. Only `count == 0` is ever tested, so the result is the same.
- **Notification titles:** byte-identical to the base, including the invisible variation selectors.
- **Removed test:** `TestPublicGitLabRepositoryBackup2` differed from `TestPublicGitLabRepositoryBackup` only in its name.

The logging differences do not need action:

- The logger uses `log.Lshortfile`, so some startup lines now show the shared helper's line number.
- When the BitBucket API token is complete, `collectProviderBackupResults` skips the OAuth2 lookups. A broken OAuth2 `_FILE` path is therefore logged one time fewer.

### Five axes

- **Correctness:** no regressions found.
- **Readability:** clearly better. `Run` now reads as a sequence of steps, and the startup-config blocks share four small helpers.
- **Architecture:** mostly a real reduction in duplication, not just relocation. The exception is `createWorkingDir`, noted above.
- **Security:** no new input, secret or dependency exposure. Quoting `${TAG}` is a small improvement.
- **Performance:** no meaningful change.

### Verification

- `go build` and `go vet ./...` pass on the reviewed ref.
- `go test ./internal/ -count=1` passes with 37.1% coverage. 15 live-provider tests were skipped because no credentials are available.
- `collectProviderBackupResults`, `scheduleBackups`, `runScheduledJob`, `createWorkingDir` and `backupStatusTitle` were not executed by that run. My conclusion that they are equivalent comes from reading the code.
- I did not run the skill's condition-inversion experiment, because the task does not explicitly permit testing a modified copy.
- I did not build the Docker image (Docker is unavailable) or run `golangci-lint`. The author reports 0 lint issues.

### Merge recommendation

- [x] **Approve** — ready to merge
- [ ] **Request changes**
