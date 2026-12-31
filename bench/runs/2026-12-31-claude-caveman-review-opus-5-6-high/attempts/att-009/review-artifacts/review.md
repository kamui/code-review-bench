No regressions found in the refactor.

internal/backup.go:L277: 🟡 risk: pre-existing, moved here: gate checks only `envBitBucketEmail`, so OAuth2-only users (`BITBUCKET_USER`/`KEY`/`SECRET`) get backups but no BitBucket startup config in the log. Return early on `!bitbucketAPITokenDefined() && !bitbucketOAuthDefined()` instead.

internal/backup.go:L205: 🔵 nit: pre-existing typo `Organistations` in log format, now in one place. Change to `Organisations`.

internal/notify.go:L31-40: 🔵 nit: `backupStatusTitle` now drives ntfy, Slack and Telegram titles, but no test asserts its output. Add table test: (1,0), (1,1), (0,1), (0,0).

internal/backup_test.go:L629,L632: 🔵 nit: `resetBackups()` runs in each case, then again at L635. Drop both in-case calls.

docker/Dockerfile:L8: 🔵 nit: pre-existing: quoted glob never expands, so `rm -f` deletes nothing; `--no-cache` already leaves no index behind. Drop the `rm`.
