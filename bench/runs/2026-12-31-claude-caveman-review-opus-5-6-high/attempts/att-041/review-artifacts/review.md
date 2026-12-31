No behavior regressions found in the refactor. `go test ./internal/` passes offline; live provider tests skipped, Dockerfile not built.

internal/backup.go:L277: 🟡 risk: pre-existing: `displayBitBucketStartupConfig` gates on `BITBUCKET_EMAIL` only. OAuth-only setups back up but log no BitBucket config; email without token logs config for a backup that never runs. Gate on `bitbucketAPITokenDefined() || bitbucketOAuthDefined()`, same as L101.

internal/backup.go:L219: 🟡 risk: pre-existing: `logProviderCompareMethod` reads via `GetEnvOrFile`, but providers get `os.Getenv` (e.g. `internal/github.go:34`). `GITHUB_COMPARE_FILE` containing `refs` logs `refs`, runs `clone`. Use `os.Getenv` here, or `GetEnvOrFile` in the providers.

internal/backup.go:L195-199: 🔵 nit: pre-existing: Sourcehut missing from `displayStartupConfig`. `SOURCEHUT_COMPARE`, `SOURCEHUT_BACKUPS` and `SOURCEHUT_BACKUP_LFS` take effect but are never logged. Add `displaySourcehutStartupConfig` using the new helpers.

internal/backup.go:L205: 🔵 nit: typo `Organistations` carried into shared helper. Change to `Organisations`; one edit now fixes GitHub, Gitea and Azure DevOps.

internal/notify.go:L31-40: 🔵 nit: `backupStatusTitle` has no test (0% coverage offline) and now drives Telegram, ntfy and Slack titles. Add table test: `(1,0)`, `(1,1)`, `(0,1)`, `(0,0)`.

internal/notify.go:L27-28: 🔵 nit: `titleBackupsErrors` and `titleBackupsFailed` start with a stray invisible U+FE0F before the emoji, copied from the old literals. Delete the leading codepoint; keep the one after `⚠`.

internal/backup_test.go:L629-635: 🔵 nit: each case calls `resetBackups()`, then L635 calls it again. Drop the two in-case calls.

docker/Dockerfile:L8: 🔵 nit: quoted glob in `rm -f "/var/cache/apk/*"` never expands, so it deletes nothing. Drop the line; `--no-cache` already covers it.
