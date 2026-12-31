No regressions found in the refactor. `go test ./internal/` passes; live-credential tests skip, Dockerfile not built.

internal/backup.go:L277: 🔵 nit: (pre-existing) `displayBitBucketStartupConfig` checks only `envBitBucketEmail`, so OAuth2-only setups run backups but log no BitBucket config. Gate on `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` in a follow-up, since it changes log output.

internal/backup_test.go:L629-632: 🔵 nit: per-case `resetBackups()` calls are redundant; the one after the `switch` (L635) always runs. Delete both.

docker/Dockerfile:L8: 🔵 nit: (pre-existing) quoted `"/var/cache/apk/*"` never globs, so this `rm` does nothing; `apk --no-cache` already keeps no cache. Drop the line and the trailing `\` on L7.
