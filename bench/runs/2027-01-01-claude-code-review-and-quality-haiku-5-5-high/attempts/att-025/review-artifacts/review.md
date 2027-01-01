# Code review: `jonhadfield/soba#195` — "refactor: resolve SonarQube findings"

**Reviewed ref:** `review-head` = `136a4850df9aec8cf8813b27ba1533d4a17bc642`, matching the PR head. The clone was clean (`git status --short` empty) before and after the review. Range reviewed: `main...review-head` (merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`, 4 files, +312 / −305, one commit).

**Verdict: Approve.** The PR is already merged. It has no Critical or Required (unprefixed) items. The findings below are optional or pre-existing.

## Verification

- `go test ./internal/ -count=1` (offline, `GOPROXY=off`, `GOTOOLCHAIN=local`): **ok**. Provider tests that need credentials skip offline, so the pass says little about the refactored provider paths.
- `go vet ./internal/`: no output.
- Equivalence checked by reading the diff against `main`, in particular:
  - Log lines and their order in `displayStartupConfig`, including the `Gitlab backup LFS` label casing, which is kept as before.
  - Provider counting in `checkJustTokenProvider` and `checkUserAndPasswordProvider`.
  - Order of `validateStartupConfig` and `createWorkingDir` in `Run`, and the interval and cron branches, which now go through `runScheduledJob`.
  - Notification title bytes. The emoji variation-selector prefix is preserved in `titleBackupsErrors` and `titleBackupsFailed`.
  - `TestPublicGitLabRepositoryBackup2` is byte-identical to `TestPublicGitLabRepositoryBackup` apart from its name, so removing it loses no coverage.
- **Not run:** the condition-inversion (mutation) experiment. The task does not explicitly permit mutating a disposable copy, so I did not run it. This is a limitation: I cannot say from execution whether the suite would catch a flipped condition in the new helpers. The test-coverage finding below is based on reading the tests.

## Five-axis assessment

1. **Correctness:** No regression found. Each extracted helper matches the original branch logic I could trace. The one behavioural difference is noted under FYI.
2. **Readability and simplicity:** Improved. Several long functions are now short orchestrators. Minor nit on an `int` return used as a boolean.
3. **Architecture:** The decomposition is sound. Per-provider display logic moved into small helpers, and the bitbucket credential checks are shared between `checkProvidersDefined` and `collectProviderBackupResults`, which removes duplication. `backup.go` is 774 lines, under the ~1000-line signal. The Dockerfile change is unrelated to the Go refactor and could have been separate.
4. **Security:** No change in the security surface. Credential lookups and `GetEnvOrFile` calls are unchanged in what they read.
5. **Performance:** No material change.

## Findings

**Consider: the refactor has no offline test that pins its behaviour.** The PR says behaviour and log output are unchanged, but no test in the package names `displayStartupConfig`, `checkProvider`, `checkJustTokenProvider`, `checkUserAndPasswordProvider`, `collectProviderBackupResults`, `backupStatusTitle` or `runScheduledJob`. The only refactored function a test names directly is `checkProvidersDefined`, via `TestCheckProvidersFailureWhenNoneDefined`. The provider tests skip without credentials. So a swapped label, a wrong default compare method, or a changed partial-credential error string would pass the suite. This gap predates the PR, but the PR relies on the same suite to claim behaviour is unchanged. Suggested fix: add characterization tests that capture `logger` output for `displayStartupConfig` with fake env vars, and table-driven tests for `checkUserAndPasswordProvider` partial-credential error text and `backupStatusTitle` for the three outcomes.

**Nit: `checkUserAndPasswordProvider` returns `int` 0/1 and the caller uses it as an increment.** Its only use is `count += checkUserAndPasswordProvider(...)`, so the return is really a boolean. Returning `bool` and writing `if checkUserAndPasswordProvider(provider, &outputErrs) { count++ }` states the contract directly.

**Nit: the Dockerfile change is bundled with the Go refactor.** The Dockerfile edits do not depend on the Go changes, and separate changes are easier to review. These are small cleanups, so bundling is acceptable at reviewer discretion, and this is optional.

**Pre-existing: `rm -f "/var/cache/apk/*"` in `docker/Dockerfile` (line 8) is a no-op.** The quoted glob is not expanded by the shell, so nothing is removed. `apk add --no-cache` already avoids writing the cache, so the line does nothing either way. The PR moved this line into a merged `RUN` and quoted `${TAG}` elsewhere, but left this one as it was. Suggested fix: delete the line, or use `rm -rf /var/cache/apk/*` without quotes if the cleanup is wanted.

**FYI: BitBucket counting in `checkProvidersDefined` was order-dependent on `main`; it is now deterministic.** On `main`, when both BitBucket API-token and OAuth credentials are complete, the count was 1 or 2 depending on map iteration order, because the OAuth branch checked a flag that only the API-token branch sets. The refactor computes the flag up front, so the count is always 1. The only consumer is `if count == 0` at line ~712, so nothing observable changes. The PR's "behaviour unchanged" is accurate in effect. This is a fix of latent nondeterminism, not a regression.

## Merge recommendation

**Approve.** Nothing here blocks a merge. The refactor is behaviour-preserving on reading, the offline suite passes, and the test-coverage gap is the main thing to address in a follow-up. The PR is already merged, so the findings are for follow-up rather than pre-merge action.
