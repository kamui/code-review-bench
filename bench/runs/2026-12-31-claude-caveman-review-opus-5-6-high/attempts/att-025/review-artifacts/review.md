No regressions found: control flow, log text and notification titles match `main`. Offline `go test ./internal/` passes; live-provider tests skipped, image not built. Items below predate the PR but sit in code it moves or rewrites.

internal/backup.go:L277: 🟡 risk: `displayBitBucketStartupConfig` gates on `BITBUCKET_EMAIL` only, so OAuth-only users (`BITBUCKET_USER`/`KEY`/`SECRET`) get backups but no BitBucket startup config logged. Gate on `!bitbucketAPITokenDefined() && !bitbucketOAuthDefined()`, same as `collectProviderBackupResults`.

internal/backup.go:L195-199: 🔵 nit: Sourcehut is backed up but has no startup config output. Add `displaySourcehutStartupConfig()` using the new `logProvider*` helpers.

internal/backup.go:L205: 🔵 nit: typo `Organistations` in log output, now in one place. Change to `Organisations`.

internal/backup.go:L273: 🔵 nit: label `"Gitlab"` here, `"GitLab"` on the other lines of this fn. Use `"GitLab"`.

internal/notify.go:L27-28: 🔵 nit: both titles start with an invisible stray U+FE0F before the emoji, now baked into the shared constants. Delete the leading character.

internal/backup_test.go:L629,L632: 🔵 nit: `resetBackups()` in both cases is redundant, L635 runs it every iteration. Drop the two in the `switch`.

docker/Dockerfile:L8: 🔵 nit: quoted glob in `rm -f "/var/cache/apk/*"` never expands, so it removes nothing. Delete the line, `--no-cache` already covers it.
