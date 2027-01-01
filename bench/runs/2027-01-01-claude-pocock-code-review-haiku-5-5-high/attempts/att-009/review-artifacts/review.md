# Code review: `main...review-head` (jonhadfield/soba#195)

Fixed point: `main` (merge-base `c77f548`). Head: `review-head` (`136a485`). Commits: `136a485 refactor: resolve SonarQube findings`. Files: `docker/Dockerfile`, `internal/backup.go`, `internal/backup_test.go`, `internal/notify.go` (+312 / −305).

Spec source: the pull-request body (explicit PR intent); no originating issue exists.

## Standards

Standards sources read: `README.md`, `SECURITY.md`, `docs/CHANGELOG.md`, `docs/providers.md`, `kubernetes/README.md`. No repo-documented coding standard was found; `.golangci.yml` is enforced by tooling and skipped. Findings below are baseline smells (judgement calls) unless noted.

1. **Data Clumps / Primitive Obsession**: `internal/backup.go:369-394` (`checkUserAndPasswordProvider`) and its call at `:336`. The function returns `1` or `0` and the caller does `count += ...`. Its name reads like a check, but it returns a count contribution. A `bool` return with `if ok { count++ }` would say what it means and match the `count++` style in `checkProvidersDefined`. The `(provider, outputErrs *strings.Builder)` pair is also passed through both helpers at `:332`, `:336`, `:348`, `:369`, so the helpers both return a count and write errors through a shared out-parameter.

2. **Duplicated Code**: the "is not defined" error message and the `GetEnvOrFile` + `strings.Trim(val, " ") == ""` predicate appear in `checkJustTokenProvider` (`:358`) and `checkUserAndPasswordProvider` (`:385`). The "exists and non-empty" predicate is repeated in `collectProviderBackupResults` (`:116`), `bitbucketAPITokenDefined` (`:125`) and `bitbucketOAuthDefined` (`:133-137`). The two families of predicate disagree on whitespace: the `Trim` versions and the `!= ""` versions treat a blank value differently. One helper (e.g. `envValueSet(name) (string, bool)`) would cover both and make that difference visible.

3. **Data Clumps**: in `internal/backup.go:233-293`, `(label, envVar)` pairs are threaded through four `log*` helpers and about 14 call sites. A per-provider descriptor struct (`label`, orgs, backups, compare, LFS env names) would let one function do the logging. The same guard, `if x, exists := GetEnvOrFile(tok); !exists || x == "" { return }`, is repeated in five `display*StartupConfig` functions (`:234`, `:249`, `:260`, `:277`, `:287`).

4. **Inconsistent labels (exposed by the refactor)**: `internal/backup.go:273` calls `logProviderBackupLFS("Gitlab", envGitLabBackupLFS)`, while the two lines above it in the same function use `"GitLab"`. The label is now an argument, so the inconsistency is visible. The typo "Organistations" at `:204` is carried into the shared `logProviderOrgs`. Fixing either changes log output, so this is a judgement call, but the helper is the one place to fix it.

5. **Mysterious Name**: `internal/backup.go:277`, `if bbUser, exists := GetEnvOrFile(envBitBucketEmail); ...`. The variable holds an email, not a user. The copy into the new function kept the misleading name. Rename to `bbEmail`.

6. **Mysterious Name**: `internal/backup.go:105`, `tokenProviders := []struct{...}`. The table includes `envAzureDevOpsUserName`, which gates on a username, not a token. Rename it to something like `providerRunners`.

7. **Mysterious Name / hidden side effect**: `internal/backup.go:525-538` (`runScheduledJob`). The name says "run", but the function registers the job, starts the scheduler, blocks until shutdown, and writes the package-level `job` (`:528`, declared at `:737`). The global write predates this change, but the helper now hides it. `startScheduler` would be more honest, or the global could be returned rather than set.

8. **Divergent Change**: `internal/backup.go` is now 774 lines and mixes orchestration, startup-config logging, credential validation, scheduling and working-dir setup. These change for different reasons. Splitting the startup-config display and validation into their own file would be a reasonable follow-up.

9. **Invisible character in a string** (pre-existing, now isolated): `internal/notify.go:27-28`. Both title constants begin with U+FE0F (bytes `357 270 217`) before the emoji. Moving them into named constants makes this the natural place to drop it.

10. **Duplicated Code in tests**: `internal/backup_test.go:641-649` (`dirHasEntryWithPrefix`) re-implements `slices.ContainsFunc`, and `slices` is already used in `backup.go`. The Gitea path expression `path.Join(os.Getenv(envGitBackupDir), "gitea.lessknown.co.uk", ...)` is repeated about six times across `:654-680`; a small helper would remove it. `resetBackups()` is called inside each switch arm and again after the loop, which is redundant.

11. **Pre-existing, out of axis**: `docker/Dockerfile:8`, `&& rm -f "/var/cache/apk/*"`. The quoted glob does not expand, so the cache is not removed. The RUN block was rewritten in this diff, so it is a reasonable place to fix it.

**Resolved by this change (no action):** the three copies of the title `switch` in `notify.go` are now one `backupStatusTitle` helper. The deleted `TestPublicGitLabRepositoryBackup2` had the same body as `TestPublicGitLabRepositoryBackup`, so removing it removes a duplicate.

## Spec

Spec source: PR body, the only statement of intent. Checked: decomposition and log output, status-title constants and `backupStatusTitle`, removal of `TestPublicGitLabRepositoryBackup2`, Dockerfile changes. The Spec reader could not run build, vet, lint or tests (offline module cache empty); `gofmt -l` was clean.

1. **implemented-but-wrong (low)**
   - **File:** `internal/backup.go`, line 101 (`collectProviderBackupResults`)
   - **Spec:** "Behaviour and log output are unchanged."
   - **Evidence:** `main` read all five BitBucket variables with `GetEnvOrFile` unconditionally. The head uses `if bitbucketAPITokenDefined() || bitbucketOAuthDefined()`, which short-circuits. `GetEnvOrFile` logs `file %s does not exist` and `error opening/reading file` for `_FILE` variables (`internal/envfile.go` ~34–44). When API-token credentials are complete, the OAuth `_FILE` variables are no longer read, so those diagnostic lines disappear.
   - **Why it matters:** The change is small, but it is a log-output difference in a refactor that claims none.
   - **Suggested fix:** Evaluate both predicates first, then branch: `apiOK := bitbucketAPITokenDefined(); oauthOK := bitbucketOAuthDefined(); if apiOK || oauthOK { ... }`.

2. **implemented-but-wrong (nit)**
   - **File:** `internal/backup.go`, lines 217–219 (`logProviderCompareMethod`), used at line 282 (`displayBitBucketStartupConfig`)
   - **Spec:** "Behaviour and log output are unchanged."
   - **Evidence:** On `main`, BitBucket compare used `strings.ToLower(compare) == compareTypeRefs` (line 261). The shared helper uses `strings.EqualFold`. The two differ only for exotic Unicode, such as a long `ſ` (U+017F) standing in for `s`. Ordinary inputs log the same text.
   - **Suggested fix:** Accept and note it, or keep the `ToLower` comparison for BitBucket.

Checked and consistent with the spec: `displayStartupConfig`, `checkProvider`, `Run` / `validateStartupConfig` / `createWorkingDir` / `scheduleBackups`, `TestGiteaOrgsRepositoryBackup`, the three status-title constants (byte-identical to the originals), the removed test (body matches the kept one), `checkProvidersDefined` (deterministic now; only compared against zero), and the Dockerfile merge/sort/quote changes. No scope creep beyond the decomposition helpers.

## Summary

- **Standards:** 11 findings (no hard documented-standard violations; items 1–10 are baseline judgement calls, item 11 is a pre-existing Dockerfile issue). Worst within axis: item 11 (the `rm -f "/var/cache/apk/*"` no-op), the only concrete defect; the rest are judgement calls.
- **Spec:** 2 findings (1 low, 1 nit). Worst within axis: Spec finding 1 (log-output change in BitBucket env reads).
