## Standards

No documented coding standard was violated. These six observations are judgment calls. Several carry forward patterns already present on `main`.

- **Possible Mysterious Name** — `internal/backup.go:95–117`. `tokenProviders` includes `{envAzureDevOpsUserName, AzureDevOps}`. The table checks one variable per provider, which can obscure Azure’s requirement for both a username and a PAT. Rename the table to `providersByEnvVar` and clarify that it selects providers after startup validation.

- **Possible Duplicated Code** — `internal/backup.go:473–478`. `workingDIR := os.Getenv(envGitWorkingDir)` and the fallback to `filepath.Join(backupDIR, workingDIRName)` repeat `resolveWorkingDir` at lines 140–146. If the two implementations diverge, creation and cleanup could use different directories. Use `workingDIR := resolveWorkingDir(backupDIR)`.

- **Possible Data Clumps** — `internal/backup.go:233–294`. The startup helpers repeatedly pair provider labels with configuration keys. `logProviderCompareMethod("GitLab", envGitLabCompare)` and `logProviderBackupLFS("Gitlab", envGitLabBackupLFS)` show how the labels can drift. Reuse a single display name per provider, keeping the existing `Gitlab` spelling explicit for LFS while log compatibility is required.

- **Possible Duplicated Code** — `internal/backup.go:372–388`. For partial credentials, `checkUserAndPasswordProvider` repeats `val, exists := GetEnvOrFile(param)` and the blank check. If a credential file changes between passes, the reported missing parameters can disagree with the initial count. Collect missing parameter names on the first pass and report them when only some credentials are present.

- **Possible Duplicated Code** — `internal/backup_test.go:626–635, 654–679`. Both Gitea cases call `resetBackups()` just before the unconditional call, causing an extra directory sweep. Both assertion helpers also repeat `require.Len(t, entriesOrgTwo, 2)` and the same two `dirHasEntryWithPrefix` checks. Keep the unconditional cleanup and extract the shared org-two assertions.

- **Possible Data Clumps / Repeated Switches** — `internal/notify.go:31–40, 104, 191, 216`. `backupStatusTitle(succeeded, failed)` classifies the same counts as the switch in `internal/backup.go:74–83`. A future change to zero-result handling could leave logs and notifications reporting different outcomes. Consider classifying the outcome once and using it for both formats.

## Spec

The requested helper extractions, duplicate test removal, notification titles and Dockerfile edits are present. I found no unrelated changes.

- **Minor change to Bitbucket warnings** — `internal/backup.go:101`. The PR says “Behaviour and log output are unchanged.” With valid API credentials and a missing `BITBUCKET_SECRET_FILE`, `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` skips the OAuth lookup. `Bitbucket()` still reads the file at `internal/bitbucket.go:21`, so each backup logs the warning once instead of twice. Provider selection is unchanged. Evaluate both helpers into local variables before applying `||` to preserve the warning count.

**Verification** — The sandbox blocked the local listener for `TestGithubRepositoryBackupWithMockAPI`. With that test excluded, 22 top-level tests in `./internal/` passed and 16 skipped without provider credentials. Docker and SonarQube were unavailable for independent verification.

**Summary** — Standards had 6 judgment calls, with inconsistent diagnostics from repeated credential reads the main concern. Spec had 1 minor finding, a missing Bitbucket warning per backup when an OAuth file is unavailable and API credentials are complete.
