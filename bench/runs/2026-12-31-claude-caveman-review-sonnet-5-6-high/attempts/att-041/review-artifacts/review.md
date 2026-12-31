No bugs or risks found in the refactor. `go test ./internal/ -count=1` passes; credential-gated tests skip, so the rewritten Gitea org assertions were not run.

internal/backup.go:L277: 🔵 nit: pre-existing: `displayBitBucketStartupConfig` gates only on `envBitBucketEmail`, so OAuth2-only setups log no BitBucket retention/compare/LFS config. In a follow-up, gate on `bitbucketAPITokenDefined() || bitbucketOAuthDefined()`.

internal/backup_test.go:L629-635: 🔵 nit: per-case `resetBackups()` (L629, L632) is immediately repeated by the one at L635. Drop the two inside the `switch`.

docker/Dockerfile:L8: 🔵 nit: pre-existing: quoted `"/var/cache/apk/*"` never globs, so `rm -f` removes nothing. Delete the line; `--no-cache` already covers it.
