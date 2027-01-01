# Code review: `main...review-head` (soba#195, "refactor: resolve SonarQube findings")

Fixed point: `main` (merge-base `c77f548`). Head: `review-head` (`136a485`). Diff: 4 files, +312 / −305, 1 commit.
Spec source: no originating issue. The pull-request body is the stated intent and serves as the spec.
Standards sources: `README.md`, `docs/providers.md`, `docs/CHANGELOG.md`, `.golangci.yml` (tooling-enforced, not re-reported). No AGENTS.md, CLAUDE.md, CONTRIBUTING.md or CODING_STANDARDS.md exists at the merge-base.

## Standards

**(a) Documented standards.** No hard violations. The sources checked were README.md, docs/providers.md, docs/CHANGELOG.md, and .golangci.yml (tooling-enforced, so not re-reported). There is no AGENTS.md, CLAUDE.md, CONTRIBUTING.md, or CODING_STANDARDS.md. A search of docs/, .github/, SECURITY.md, and kubernetes/ found no code-style rules. The CHANGELOG is organised per release with no per-change entry rule, so the diff's lack of a changelog entry is not a breach. The Dockerfile still installs `git-lfs`, which the README says the image includes. The one documented-spelling point is finding 6.

**(b) Baseline smells and findings**

1. **`internal/backup.go:117`** (also 101, 234, 249, 260, 277, 287, 352)
   - Severity: judgement call. Rule: Duplicated Code, with a Shotgun Surgery angle.
   - Hunk: `if val, ok := GetEnvOrFile(p.envVar); ok && val != "" {` and `if ghToken, exists := GetEnvOrFile(envGitHubToken); !exists || ghToken == "" {`
   - Explanation: "provider is configured" is the same predicate, written in both polarities, in at least seven places. The predicates also disagree. Backup collection (line 101) accepts BitBucket API token or OAuth, but `displayBitBucketStartupConfig` (line 277) gates only on `BITBUCKET_EMAIL`, so OAuth-only users get no startup config. That disagreement was carried over from the original code. Adding a provider means editing several of these sites.
   - Fix: add one `providerEnvSet(envVar string) bool` helper and use it in all sites. Decide once whether BitBucket's display gate should match its backup gate.

2. **`internal/backup.go:737`** (used at line 35; assigned at line 528 in `runScheduledJob`)
   - Severity: judgement call. Rule: Mysterious Name.
   - Hunk: `var job gocron.Job`, with `if job == nil && failed > 0 {`
   - Explanation: `job` doesn't say what it holds. Its nil-ness is used as a mode flag (one-shot vs scheduled). The refactor moved the assignment into `runScheduledJob`, whose doc comment doesn't mention that it sets this global.
   - Fix: rename it (e.g. `scheduledJob`) and state the side effect in the doc comment, or pass an explicit `scheduled bool` into `execProviderBackups`.

3. **`internal/backup.go:443`**
   - Severity: judgement call. Rule: Mysterious Name.
   - Hunk: `func validateStartupConfig() (string, error) {` ending in `return backupDIR, nil`
   - Explanation: the name says "validate", but the function also normalises the directory (`TrimSuffix`) and returns it, which the caller at line 412 depends on.
   - Fix: split into `backupDirFromEnv() (string, error)` and a validation-only function, or rename to `resolveBackupDir`.

4. **`internal/backup.go:233`** (`displayGitHubStartupConfig` and the four sibling display functions)
   - Severity: judgement call. Rule: Data Clumps.
   - Hunk: `logProviderOrgs("GitHub", envGitHubOrgs)`, `logProviderCompareMethod("GitHub", envGitHubCompare)`, `logProviderBackupLFS("GitHub", envGitHubBackupLFS)`
   - Explanation: each provider's label and its 3–4 env-var names always travel together through separate calls.
   - Fix: a small `providerEnv{label, orgsVar, backupsVar, compareVar, lfsVar string}` value, with one table-driven loop that replaces the five display functions.

5. **`internal/backup.go:1`** (file-level; 774 lines)
   - Severity: judgement call. Rule: Divergent Change.
   - Explanation: one file changes for unrelated reasons. These are startup log wording (190–293), credential detection (97–140, 330–400, 680–720), scheduling and shutdown (491–560), and run orchestration.
   - Fix: move the startup-config display code to its own file, and the credential predicates to a provider-config file.

6. **`internal/backup.go:205`** (and `backup.go:273`)
   - Severity: judgement call (nit). Rule: documented spelling (docs/providers.md uses "organisations" throughout) and label consistency.
   - Hunk: `logger.Printf("%s Organistations: %s", label, ...)` and `logProviderBackupLFS("Gitlab", envGitLabBackupLFS)`
   - Explanation: the log text misspells "Organisations". The "Gitlab" label differs from the "GitLab" used in the same function. Both were carried over from the original, but the refactor moved them into new helpers.
   - Fix: change to "Organisations" and "GitLab". Check whether misspell already flags the first one; if it does, this is tool-enforced and should be dropped.

7. **`internal/notify.go:27`** (and line 28)
   - Severity: judgement call (nit). Rule: Mysterious Name / hidden content.
   - Hunk: `titleBackupsErrors    = "️⚠️ soba backups completed with errors"` (also `titleBackupsFailed`)
   - Explanation: both literals start with U+FE0F (a variation selector with no base character). It was present in the original code. Promoting the literals to named constants makes the invisible prefix easy to see, and it is not rendered. It is not a documented standard.
   - Fix: remove the leading U+FE0F. This changes the bytes sent to Slack, Telegram, and ntfy titles, so confirm that is acceptable.

8. **`internal/backup_test.go:629`** (also 632, 635)
   - Severity: judgement call (nit). Rule: Duplicated Code (redundant calls).
   - Hunk: `case sobaOrgTwo: assertGiteaOrgTwoOnlyBackedUp(t); resetBackups()` … `resetBackups()` again after the switch.
   - Explanation: `resetBackups()` runs in each case and again unconditionally after the switch, so the two case-level calls do nothing extra. This shape predates the change.
   - Fix: delete the two case-level calls.

9. **`internal/backup_test.go:654`** (and 656, 668–672)
   - Severity: judgement call. Rule: Duplicated Code.
   - Hunk: `require.DirExists(t, path.Join(os.Getenv(envGitBackupDir), "gitea.lessknown.co.uk", sobaOrgTwo))`
   - Explanation: the same backup-path expression appears seven times across the two new helpers, each with its own `os.ReadDir` and `require.NoError` pair. Extracting `dirHasEntryWithPrefix` was the right step, but this path shape is still repeated.
   - Fix: add `giteaOrgDir(org string) string` and a `readOrgEntries(t, org)` helper.

**No findings in these categories:** Repeated Switches (resolved: `backupStatusTitle` at `notify.go:31` now serves all three call sites at lines 104, 191, and 216); Feature Envy; Middle Man; Refused Bequest (not applicable); Speculative Generality (the variadic `options` in `runScheduledJob` has two real callers); Message Chains. The Dockerfile changes raise no standards issues.

**Out of axis, noticed but not scored:** `docker/Dockerfile:8` has `rm -f "/var/cache/apk/*"`. The quoted glob is not expanded by the shell, so the cache is not cleared. This line is pre-existing and unchanged in the diff.

Not built or run; the review was read-only.

**Standards summary: 9 findings — 0 hard violations, 9 judgement calls (3 of them nits: findings 6, 7, 8). Worst: finding 1 (provider-configured predicate duplicated and inconsistent for BitBucket).**

## Spec

**Findings (Spec axis)**

1. **`internal/backup.go:101`** (category c, low severity)
   - Spec line: *"Behaviour and log output are unchanged."*
   - Explanation: `collectProviderBackupResults` now uses `bitbucketAPITokenDefined() || bitbucketOAuthDefined()`. The short-circuit means the OAuth env and `_FILE` lookups are skipped when the API-token credentials are complete. `GetEnvOrFile` (`internal/envfile.go`) logs "file … does not exist" or "error opening file" when a `_FILE` path is bad. The old `runProviderBackups` read all five BitBucket variables eagerly, so those lines were emitted.
   - Failure scenario: `BITBUCKET_EMAIL` and `BITBUCKET_API_TOKEN` are set, `BITBUCKET_KEY_FILE=/nonexistent`, and another provider is configured. Old: each backup run logs `file /nonexistent does not exist`. New: that line is missing from the per-run output. `checkProvidersDefined` still reads it once at startup in both versions, so the change is one line per run.
   - Suggested fix: evaluate both checks before combining them, e.g. `apiOK := bitbucketAPITokenDefined(); oauthOK := bitbucketOAuthDefined(); if apiOK || oauthOK {`.

2. **`internal/backup.go:217-219`, with the BitBucket call at `:282`** (category b, low severity)
   - Spec line: *"Behaviour and log output are unchanged."*
   - Explanation: the new shared `logProviderCompareMethod` uses `strings.EqualFold(compare, compareTypeRefs)`. The original BitBucket block used `strings.ToLower(compare) == compareTypeRefs`. The two disagree on folded inputs such as U+017F (ſ). I checked this with a standalone Go snippet outside the repo: for `"refſ"`, `ToLower(...) == "refs"` is false and `EqualFold(..., "refs")` is true.
   - Failure scenario: `BITBUCKET_COMPARE="refſ"`. Old log: `BitBucket compare method: clone`. New log: `BitBucket compare method: refs`. The raw env value is also passed to the library at `internal/bitbucket.go:59` as `DiffRemoteMethod`, so the log may now disagree with what the backup actually does. I did not verify how the library compares the value.
   - Suggested fix: keep `ToLower` semantics for BitBucket, for example by passing a comparison function or a flag into the helper. Alternatively, change the other providers to `ToLower` too, but only if that is acknowledged as an intentional change.

**Category (a), missing or partial requirements: 0.** All five named functions (`runProviderBackups`, `displayStartupConfig`, `checkProvider`, `Run`, `checkProvidersDefined`) have helpers. The status titles are constants behind `backupStatusTitle`, and the title bytes match the originals. The duplicate test is byte-identical to the one kept. The Dockerfile has the same apk set, sorted, with the URL quoted. The SonarQube counts were not verified, as that needs the analysis tool.

**Checked with no behavioural difference found:** `Run` ordering and error paths, `validateStartupConfig` (including trimming), `createWorkingDir`, `scheduleBackups`/`runScheduledJob` (same arguments, same `job` global, same fall-through), `collectProviderBackupResults` provider order and nil-slice result, the `checkProvider` counts and error text, `displayStartupConfig` message order and casing (including `Gitlab backup LFS`), and the Gitea test assertion set and `resetBackups` sequence.

**Notes, not findings:**
- The old `bitbucketAPITokenComplete` in `checkProvidersDefined` depended on map iteration order, so the count could be 1 or 2. The new code always gives 1. Only `count == 0` is read, so nothing observable changes.
- `docker/Dockerfile` line 8, `rm -f "/var/cache/apk/*"`, is pre-existing and not touched by this diff. The quotes stop the glob from expanding, so it is a no-op.
- Go build, vet, lint and tests were not run by this review.

**Spec summary: 2 findings (a: 0, b: 1, c: 1). Worst: finding 2 (BitBucket compare-method matching changed from `ToLower` to `EqualFold`, contrary to "behaviour unchanged"; low severity).**

## Summary

Standards: 9 findings (0 hard, 9 judgement calls). Worst: finding 1 (duplicated, inconsistent provider-configured predicate). Spec: 2 findings (0 missing, 1 scope/behaviour change, 1 implementation drift). Worst: finding 2 (case-folding change). Each axis is reported separately; no cross-axis ranking.
