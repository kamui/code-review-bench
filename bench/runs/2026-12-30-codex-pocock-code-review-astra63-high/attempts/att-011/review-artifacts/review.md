## Standards

No documented standard violations found. Both findings are judgment calls.

- **Possible Mysterious Name** — `internal/backup.go:95–117` (low). The `tokenProviders` table includes `{envAzureDevOpsUserName, AzureDevOps}`. The loop checks one environment variable per provider, so the name and the comment about “complete credentials” overstate what it verifies. Azure’s PAT is a separate setting (`README.md:82`). Rename the table to `providersByEnvVar` and describe how it selects providers after startup validation.

- **Possible Duplicated Code** — `internal/backup_test.go:654–662, 668–679` (low). Both new Gitea helpers read the same directory, check `require.Len(t, entriesOrgTwo, 2)` and assert the same two repository prefixes. This duplication predates the refactor and still requires updating both helpers when the fixture changes. Extract the checks for organization two into a shared assertion and keep the distinct checks for organization one in each helper.

## Spec

- **Bitbucket skips a credential-file warning** — `internal/backup.go:101` (low). The PR promises “Behaviour and log output are unchanged.” With valid API credentials and `BITBUCKET_SECRET_FILE` pointing to a missing file, `||` skips `bitbucketOAuthDefined()`. That removes the warning from `GetEnvOrFile` before dispatch (`internal/envfile.go:33–41`). `Bitbucket()` still reads the file after logging `backing up BitBucket repos` (`internal/bitbucket.go:12–21`), so each backup emits the warning once instead of twice. Evaluate both credential helpers separately before combining their results with `||`.

The remaining changes match the PR description. The internal Go tests passed with `TestGithubRepositoryBackupWithMockAPI` excluded because the sandbox blocked its local listener. Live provider tests skipped without credentials. Docker and SonarQube were unavailable.

**Summary** — Standards had 2 findings, with the misleading provider name the most significant. Spec had 1 finding, the missing Bitbucket warning.
