## Standards

No documented coding-standard violations found. The five findings below are judgment calls.

- **Possible Duplicated Code** at `internal/backup.go:473–478`. `createWorkingDir` repeats the `os.Getenv(envGitWorkingDir)` lookup and `filepath.Join(backupDIR, workingDIRName)` fallback used by `resolveWorkingDir`. Changing just one copy could make creation and cleanup target different directories. Use `workingDIR := resolveWorkingDir(backupDIR)` here too.

- **Possible Mysterious Name** at `internal/backup.go:95–117`. `tokenProviders` includes `{envAzureDevOpsUserName, AzureDevOps}`. The name and comment suggest this loop checks complete credentials, but it checks only the username for Azure DevOps. `README.md:82` also lists a PAT and organizations. Rename the table `providersByEnvKey` and clarify that credential validation happens separately.

- **Possible Data Clumps** at `internal/backup.go:244–293`. Each startup logger pairs a provider label with its comparison and LFS keys by hand. The existing `logProviderCompareMethod("GitLab", envGitLabCompare)` and `logProviderBackupLFS("Gitlab", envGitLabBackupLFS)` calls show how the labels can differ. Group the label and both keys in a provider configuration, preserving the existing LFS capitalization where required for log compatibility.

- **Possible Duplicated Code** at `internal/backup_test.go:628–635, 654–679`. Both cases call `resetBackups()` immediately before the loop calls it again. Both helpers also repeat `require.Len(t, entriesOrgTwo, 2)` and the same two prefix checks, so a fixture change requires two edits. Keep the loop’s reset and share the organization-two assertions in one helper.

- **Possible Repeated Switches** at `internal/notify.go:31–40` and `internal/backup.go:76–83`. The title and log switches classify the same counts independently, including `case failed > 0 && succeeded > 0:` and `case succeeded > 0 && failed > 0:`. A future change to the zero-backup case could leave the two messages inconsistent. Classify the outcome once and map it to the existing log message and notification title.

## Spec

- **Low severity — one fewer Bitbucket warning per run** at `internal/backup.go:101`. The PR promises “Behaviour and log output are unchanged.” With `BITBUCKET_EMAIL` and `BITBUCKET_API_TOKEN` set, `||` skips `bitbucketOAuthDefined()`. If `BITBUCKET_SECRET_FILE` points to a missing file, the warning before `backing up BitBucket repos` disappears. `Bitbucket` still reads the file and logs the warning afterward (`internal/bitbucket.go:12–21`, `internal/envfile.go:33–41`). Backup selection is unchanged. Evaluate both credential checks into local variables before combining their results with `||`.

All requested refactors are present. I found no scope creep.

The offline `internal` tests passed after excluding `TestGithubRepositoryBackupWithMockAPI`, which the sandbox prevented from opening a local socket. Live provider tests skipped without credentials. Docker and a SonarQube rescan were unavailable.

**Summary** — Standards 5, strongest concern is duplicated working-directory selection. Spec 1, a low-severity change in Bitbucket warning output.
