## Standards

No documented-standard violations found. The five findings below are judgment calls.

- **Possible Duplicated Code** — `internal/backup_test.go:654–662` and `:668–679`. Both helpers repeat `entriesOrgTwo, err := os.ReadDir(...)`, `require.Len(t, entriesOrgTwo, 2)` and both repository prefix assertions. Changes to the expected repositories require edits in two places. Extract the organization-two checks into one helper. Lines 629 and 632 also repeat `resetBackups()` immediately before the unconditional call at line 635. Keep the unconditional call alone.

- **Possible Data Clumps** — `internal/backup.go:248–293`. Calls repeatedly pair provider labels with environment keys, including `logProviderCompareMethod("GitLab", envGitLabCompare)` and `logProviderBackupLFS("Gitlab", envGitLabBackupLFS)`. The existing casing difference makes the log labels easy to change accidentally. Group each provider’s labels and keys in a startup configuration descriptor.

- **Possible Duplicated Code** — `internal/backup.go:358` and `:385`. Both validation paths write `"%s parameter '%s' is not defined.\n"` to the same builder. Changes to the diagnostic must stay in sync. Share the error-writing helper.

- **Possible Data Clumps** — `internal/notify.go:31,104,191,216`. All three senders pass the same two positional counts to `backupStatusTitle(succeeded, failed)`. Reversing them would silently change the title. A summary type could keep the counts together and own the title calculation.

- **Possible Mysterious Name** — `internal/backup.go:105–113`. `tokenProviders` includes `{envAzureDevOpsUserName, AzureDevOps}`. The name suggests every entry checks a token. Rename the table to `singleSettingProviders` to describe how it gates execution.

## Spec

- **Low — Bitbucket logs one fewer warning per backup** — `internal/backup.go:101`. The PR promises “Behaviour and log output are unchanged.” With complete API credentials, `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` skips the OAuth file reads. If `BITBUCKET_SECRET_FILE` points to a missing file, `Bitbucket` still reads it at `internal/bitbucket.go:21`, so the warning appears once per backup instead of twice. Evaluate both checks before combining their results to preserve the previous warning count.

The remaining requested changes appear implemented. This was a static review. The build, lint, test suite and SonarQube results were unverified.

**Summary** — Standards: 5 findings, worst is duplicated Gitea assertions. Spec: 1 finding, worst is the reduced Bitbucket warning count.
