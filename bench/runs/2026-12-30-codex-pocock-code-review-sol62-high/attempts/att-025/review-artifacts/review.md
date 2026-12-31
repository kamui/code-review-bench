## Standards

No documented-standard breaches found. All four findings are judgment calls.

- **Possible Duplicated Code** — `internal/backup.go:475–478` repeats the `GIT_WORKING_DIR` fallback in `resolveWorkingDir` at line 140. Startup and backup execution could resolve different directories if only one fallback changes. Replace the lookup and fallback with `workingDIR := resolveWorkingDir(backupDIR)`.

- **Possible Duplicated Code** — `internal/backup_test.go:654–662, 668–679` repeats `require.Len(t, entriesOrgTwo, 2)` and both repository prefix checks. Both cases need the same fixture updates. Lines 629, 632 and 635 also run `resetBackups()` twice per iteration. Extract the shared org-two assertions and keep only the cleanup after the switch.

- **Possible Mysterious Name** — `internal/backup.go:105–116` includes `{envAzureDevOpsUserName, AzureDevOps}` in `tokenProviders`. Azure DevOps uses a username for this check, so the name misstates the selection rule. Rename the slice to `singleEnvVarProviders`.

- **Possible Data Clumps** — `internal/notify.go:31, 104, 191, 216` uses `backupStatusTitle(succeeded, failed)` across all three notification paths. The two counts travel together and can be swapped without a compiler error. Consider a summary type with named counts and a `Title()` method.

## Spec

- **Bitbucket skips a file diagnostic** — `internal/backup.go:101` conflicts with “Behaviour and log output are unchanged.” When API credentials are complete, `||` skips `bitbucketOAuthDefined()`. If `BITBUCKET_USER_FILE` points to a missing file, `GetEnvOrFile` logs one fewer diagnostic per backup. `Bitbucket` still reads the file separately. Evaluate both credential checks into local booleans before combining them with `||`.

Static review only. Tests and the Docker build were not run.

**Summary** — Standards: 4 findings, most consequential is duplicated working-directory resolution. Spec: 1 finding, a missing Bitbucket file diagnostic.
