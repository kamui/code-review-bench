# Code review: `main...review-head` (`136a485 refactor: resolve SonarQube findings`)

There is no originating issue, so the pull-request body is the spec. The repo has no prose coding standard, so the Standards axis uses `.golangci.yml`, the Sonar config, the Makefile, the project docs and the smell baseline.

`go vet ./...` is clean and `go test ./internal/ -count=1` passes offline. Provider tests skip without credentials. `golangci-lint`, SonarQube and the Docker build were not run.

## Standards

No documented-standard violations are introduced by this change. Everything below is a judgement call.

### S1. Pre-existing, carried over: startup check ignores `GIT_BACKUP_DIR_FILE` (`internal/backup.go:444`)

```go
backupDIR, backupDIRKeyExists := os.LookupEnv(envGitBackupDir)
```

- **Why it matters:** the 1.3.5 changelog entry says "Environment variables can be loaded from files using the `_FILE` suffix". `runProviderBackups` and `displayStartupConfig` both read this variable with `GetEnvOrFile`, but the startup check does not, so `GIT_BACKUP_DIR_FILE` alone is rejected with "must be set". README and `docs/providers.md` promise `_FILE` only for secrets and credentials, so this is not a clear breach.
- **Suggested fix:** use `GetEnvOrFile` in `validateStartupConfig`, as a separate behaviour change.

### S2. Possible Duplicated Code: working-directory resolution (`internal/backup.go:473-478`)

```go
func createWorkingDir(backupDIR string) error {
	// Check if GIT_WORKING_DIR is set, otherwise use default
	workingDIR := os.Getenv(envGitWorkingDir)
	if workingDIR == "" {
		workingDIR = filepath.Join(backupDIR, workingDIRName)
	}
```

- **Why it matters:** this repeats `resolveWorkingDir` (`internal/backup.go:140-146`). One copy decides which directory is created and the other which is cleaned up, so drift would leave them pointing at different places. The duplication was already in `Run`, but the change moved it into a new helper without reusing the existing one.
- **Suggested fix:** `workingDIR := resolveWorkingDir(backupDIR)`.

### S3. Possible Duplicated Code: "is this variable set and non-empty" (`internal/backup.go:117`, also `125-138`, `234`, `249`, `260`, `277`, `287`)

```go
if ghToken, exists := GetEnvOrFile(envGitHubToken); !exists || ghToken == "" {
	return
}
```

```go
return userExists && bbUser != "" && keyExists && bbKey != "" && secretExists && bbSecret != ""
```

- **Why it matters:** the same check appears in five display guards, the provider loop and both new BitBucket helpers. The idiom pre-exists, but these lines were all rewritten here. `exists` is also redundant, because `GetEnvOrFile` returns `""` whenever it returns false.
- **Suggested fix:** add a small `envDefined(names ...string) bool`. The BitBucket helpers become one-liners and the guards become `if !envDefined(envGitHubToken) { return }`.

### S4. Possible Primitive Obsession / Duplicated Code: literal provider labels (`internal/backup.go:238-293`)

```go
logProviderCompareMethod("GitLab", envGitLabCompare)
logProviderBackupLFS("Gitlab", envGitLabBackupLFS)
```

- **Why it matters:** the new `label` parameter gets repeated string literals, although `internal/constants.go:98-105` already defines `providerNameGitHub`, `providerNameGitLab` and so on. Line 273 shows the drift: "Gitlab" against "GitLab". That typo pre-exists, and keeping it fits the "log output unchanged" aim.
- **Suggested fix:** pass the `providerName*` constants. "Azure DevOps" differs from `providerNameAzureDevOps` ("AzureDevOps"), so it needs its own label constant. Correct "Gitlab" in the same follow-up.

### S5. Possible Mysterious Name: `tokenProviders` (`internal/backup.go:95-114`)

```go
// collectProviderBackupResults runs a backup for each provider with complete
// credentials and returns the per-provider results.
...
	tokenProviders := []struct {
	...
		{envAzureDevOpsUserName, AzureDevOps},
```

- **Why it matters:** Azure DevOps is keyed on a username here, and `constants.go` lists it under `userAndPasswordProviders`, not `justTokenProviders`. The new comment also overstates the check: only one variable is tested, not the Azure DevOps PAT or the Gitea and Sourcehut API URLs. The single-variable check itself pre-exists.
- **Suggested fix:** rename to something like `singleVarProviders`, and reword the comment to "each provider whose identifying variable is set".

### S6. Possible Duplicated Code: Gitea assertion helpers (`internal/backup_test.go:651-681`)

```go
entriesOrgTwo, err := os.ReadDir(path.Join(os.Getenv(envGitBackupDir), "gitea.lessknown.co.uk", sobaOrgTwo))
...
require.Len(t, entriesOrgTwo, 2)
require.True(t, dirHasEntryWithPrefix(entriesOrgTwo, "soba-org-two-repo-one"))
require.True(t, dirHasEntryWithPrefix(entriesOrgTwo, "soba-org-two-repo-two"))
```

- **Why it matters:** both new helpers contain the same org-two block, and the `path.Join(..., "gitea.lessknown.co.uk", ...)` expression appears seven times. The duplication pre-exists, but the extraction kept it.
- **Suggested fix:** one helper, `assertGiteaOrgRepos(t, org string, repoPrefixes ...string)`, that checks the directory, the entry count and the prefixes. The org-two case then adds only its `NoDirExists` check.

### S7. Redundant cleanup, no named smell (`internal/backup_test.go:626-635`, minor)

```go
case "*":
	assertGiteaAllOrgsBackedUp(t)
	resetBackups()
}

resetBackups()
```

- **Why it matters:** every iteration resets twice. This pre-exists, but it survived a rewrite meant to simplify this test.
- **Suggested fix:** drop the calls inside the cases.

### S8. Possible Repeated Switches: outcome classification (`internal/notify.go:31-40` and `internal/backup.go:76-83`, minor)

```go
switch {
case succeeded > 0 && failed == 0:
	return titleBackupsSucceeded
case failed > 0 && succeeded > 0:
	return titleBackupsErrors
default:
	return titleBackupsFailed
}
```

- **Why it matters:** `backupStatusTitle` cleanly merges three copies, but `runProviderBackups` still makes the same three-way decision with differently written conditions. That switch pre-exists and is outside the diff, and the two agree today.
- **Suggested fix:** optional. Share a small status type if either is touched again.

## Spec

Every item listed in the pull-request body is addressed, and there is no scope creep beyond the side effects below. The claim "Behaviour and log output are unchanged" is not strictly true: one log line disappears in a reachable configuration, and there are three smaller differences (P2-P5). None of them changes which providers run, exit codes, error text, the backups or the notifications.

### P1. Possible new S1192 finding (`internal/backup.go:291-293`, low, unconfirmed)

> Fixes all 13 open SonarQube findings on current code
>
> **Duplicated literals (go:S1192)**

- **Issue:** the new `displayAzureDevOpsStartupConfig` repeats the literal `"Azure DevOps"` three times. On `main` it only appeared inside longer, distinct strings.
- **Why it matters:** S1192 is understood to fire at three occurrences of a literal of this kind, so the PR may open a new finding of the type it set out to close. The rule's exact thresholds could not be checked offline.
- **Suggested fix:** use a local `const label = "Azure DevOps"`. Do not reuse `providerNameAzureDevOps`; its value is `"AzureDevOps"`, which would change the log text.

### P2. BitBucket OAuth variables are no longer always read, so a log line is lost (`internal/backup.go:101`, low, confirmed by running)

> Behaviour and log output are unchanged.

- **Cause:** the old `runProviderBackups` read all five BitBucket variables before testing them. The new `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` skips the OAuth reads when the API token is complete. `GetEnvOrFile` logs when a `*_FILE` target is missing, unreadable or oversized, so skipping a read skips its log line.
- **Input:** `BITBUCKET_EMAIL` and `BITBUCKET_API_TOKEN` set, `BITBUCKET_KEY_FILE=/nope/key`.
- **Old, per run:** `file /nope/key does not exist`, then `backing up BitBucket repos`, then `file /nope/key does not exist`.
- **New, per run:** `backing up BitBucket repos`, then `file /nope/key does not exist`.
- **Why it matters:** it contradicts the stated claim, though the new behaviour is slightly better. The lost line was a duplicate, because `Bitbucket()` still reads and logs the same variable. Provider selection is identical.
- **Suggested fix:** accept it and correct the PR text, or evaluate both helpers into locals before the `||`.

### P3. `checkProvidersDefined` reads the BitBucket API credentials before the map loop (`internal/backup.go:685`, used at `690` and `695`, low, by reading)

> Behaviour and log output are unchanged.

- **Log order:** the old reads happened when random map iteration reached that provider; they now always come first. With broken `BITBUCKET_API_TOKEN_FILE` and `GITHUB_TOKEN_FILE`, the old order of the two "does not exist" lines varied, and now BitBucket is always first.
- **Count:** with both BitBucket methods complete, the old `count` contribution was 2 if OAuth was visited first and 1 otherwise. It is now always 1. This is not observable, because `count` is only compared with 0.
- **Why it matters:** the new behaviour is better. It removes a latent order dependence and makes the "only count if not already complete" comment true. The returned errors are the same.
- **Suggested fix:** no code change; mention it in the PR description.

### P4. BitBucket compare method now uses `EqualFold` instead of `ToLower ==` (`internal/backup.go:219`, called from `282`, trivial, confirmed by running)

> Behaviour and log output are unchanged.

- **Cause:** the old BitBucket code used `strings.ToLower(compare) == compareTypeRefs`, while every other provider used `strings.EqualFold`. The shared helper applies `EqualFold` to all.
- **Input:** `BITBUCKET_COMPARE=refſ` (U+017F, long s). Old logs `BitBucket compare method: clone`; new logs `refs`. All ASCII input behaves the same.
- **Why it matters:** effectively no impact. `githosts-utils` rejects that value as an invalid method, so both log lines are wrong for it. Consistency with the other providers makes the new behaviour preferable.
- **Suggested fix:** none needed.

### P5. Log source locations changed (`internal/backup.go:203-231`, trivial)

> Behaviour and log output are unchanged.

- **Cause:** the logger uses `log.Lshortfile`. Each provider's startup lines used to carry their own `backup.go:NNN`; the organisation, retention, compare and LFS lines now share the helper's line number across providers.
- **Why it matters:** message text is unchanged and the label still identifies the provider. It only affects anything matching on the file and line prefix, and any edit to the file shifts those numbers anyway.
- **Suggested fix:** none needed; describe the message text, rather than the log output, as unchanged.

### P6. Pre-existing, carried over: `GIT_BACKUP_DIR` is read inconsistently (`internal/backup.go:444`)

- **Why it matters:** `Run`'s validation uses `os.LookupEnv`, while `displayStartupConfig` (`191`) and `runProviderBackups` (`41`) use `GetEnvOrFile`. With only `GIT_BACKUP_DIR_FILE` set, startup logs the directory and then fails with "must be set".

### P7. Pre-existing, carried over: `checkProvider` comment does not match its result (`internal/backup.go:322-325`)

- **Why it matters:** the comment says it returns "0 or 1", but Gitea and Sourcehut return 2 when both URL and token are set. An API URL alone counts as 1, which avoids the "no providers defined" error.

### P8. Pre-existing, carried over: quoted glob in the Dockerfile (`docker/Dockerfile:8`)

- **Why it matters:** `rm -f "/var/cache/apk/*"` quotes the glob, so it matches nothing. It is harmless because of `--no-cache`.

## Summary

Standards: 8 findings, 0 hard violations, worst is S2 (`createWorkingDir` duplicates the existing `resolveWorkingDir`). Spec: 8 findings, 3 of them pre-existing, worst is P2 (a skipped BitBucket OAuth read drops a log line, contradicting "Behaviour and log output are unchanged").
