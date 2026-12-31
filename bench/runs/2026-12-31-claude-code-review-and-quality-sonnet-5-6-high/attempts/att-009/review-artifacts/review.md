## Review: jonhadfield/soba#195, "refactor: resolve SonarQube findings"

**Verdict: Approve.** I found no regressions and no required changes. The refactor reduces duplication and nesting, and the items below are optional.

Reviewed `main...review-head`, head `136a4850df9aec8cf8813b27ba1533d4a17bc642`, merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`. The tree was clean and on that head before testing, and still was afterwards.

### Findings

**Consider:** `internal/backup.go:97-123`, `internal/notify.go:31-40`: the offline suite never runs two of the extracted functions. `collectProviderBackupResults` and `backupStatusTitle` both show 0% coverage, so inverting a condition in either would leave this run green. Both are now easy to test. Add a table test for `backupStatusTitle` covering (1,0), (1,1), (0,1) and (0,0). Add a dispatch test showing that no credentials gives no results and that partial Bitbucket credentials do not dispatch Bitbucket. Live tests with provider credentials may exercise the dispatcher; I could not run them.

**Optional (pre-existing):** `internal/backup.go:276-279`: `displayBitBucketStartupConfig` returns early unless `BITBUCKET_EMAIL` is set. A user on OAuth2 (`BITBUCKET_USER`/`KEY`/`SECRET`, no email) runs BitBucket backups but sees no BitBucket retention, compare or LFS lines at startup. The base behaves the same way, so this is not a regression. The new helpers make the fix small: return only when `!bitbucketAPITokenDefined() && !bitbucketOAuthDefined()`. Do it as a follow-up, since it changes log output.

**Optional:** `internal/backup.go:125-138`: the new `bitbucketAPITokenDefined` and `bitbucketOAuthDefined` helpers replace the inline checks in `backup.go`, but `internal/bitbucket.go:24-25` still spells out the same two completeness rules. Sharing one predicate, for example one that takes the values already read, would stop dispatch and authentication from drifting apart.

**Nit (pre-existing):** `docker/Dockerfile:9`: `rm -f "/var/cache/apk/*"` does nothing. The quotes stop the glob expanding, so `rm` looks for a file literally named `*`. `apk add --no-cache` already leaves no cache, so you can delete the line while you are merging this `RUN`.

**Nit (pre-existing):** `internal/backup_test.go:626-635`: both `switch` cases call `resetBackups()`, and the loop calls it again straight afterwards. The two calls inside the cases can go.

**FYI:** `internal/backup.go:102`: one small exception to "log output unchanged". `||` now short-circuits, so when API-token auth is complete the OAuth variables are not read at this point. If one of them points through `*_FILE` to an unreadable file, the file error is logged once less per run. `Bitbucket()` still reads it and logs it, so nothing is lost.

**FYI (pre-existing):** `internal/notify.go:27-28`: the "errors" and "failed" titles start with a stray U+FE0F variation selector. The new constants keep it byte for byte, which is right for a refactor. It can now be removed in one place if you want to.

### Five axes

- **Correctness:** I compared the old and new code by reading it.
  - Provider dispatch order, startup log order and labels (including the existing `Gitlab backup LFS` casing), provider counting, `Run` error paths and scheduler setup all match. The exception is the FYI log line above.
  - `checkProvidersDefined` now computes API-token completeness before the loop. Before, the BitBucket count could depend on map iteration order. Only `count == 0` is observable, so behaviour does not change.
  - BitBucket compare matching moved from `ToLower ==` to `EqualFold`, which makes no difference for ordinary input.
  - The three notification titles are byte-identical.
- **Tests:** the removed `TestPublicGitLabRepositoryBackup2` differed from `TestPublicGitLabRepositoryBackup` only in its name. The new Gitea helpers keep the same assertions.
- **Readability and architecture:** the shared log helpers and `backupStatusTitle` remove real repetition rather than only moving it. No file crosses about 1000 lines.
- **Security:** no new inputs, secrets or dependencies, and quoting `${TAG}` is a small hardening. The Dockerfile installs the same seven packages.
- **Performance:** nothing material.
- **Dead code:** I saw none introduced by this change.

### Verification

| Check | Result |
|---|---|
| `go build ./...` | passed |
| `go vet ./...` | passed |
| `gofmt -l .` | no output |
| `go test ./internal/ -count=1 -v -coverprofile=...` | passed: 39 passed and 15 skipped (tests and subtests), 37.1% statement coverage |

The tests ran offline on go1.26.5.

**Not verified:**
- **Live backups:** there are no provider credentials. `runProviderBackups`, `collectProviderBackupResults`, `scheduleBackups` and `createWorkingDir` had 0% coverage, so their equivalence rests on reading the code.
- **Condition-inversion experiment:** not performed. The task did not explicitly permit testing a mutated disposable copy, and the clone is read-only. Coverage stands in only for code that never ran; it says nothing about how well the executed lines are asserted.
- **Lint:** `golangci-lint` is not installed here, so the "0 issues" claim is unchecked.
- **SonarQube:** not available, so I could not confirm that all 13 findings are resolved.
- **Docker image:** not built, because Docker is unavailable.
