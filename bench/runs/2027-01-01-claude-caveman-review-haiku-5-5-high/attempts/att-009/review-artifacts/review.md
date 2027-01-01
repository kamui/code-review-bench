Refactor keeps behaviour. Provider order, log strings, scheduler paths and test assertions match `main`. Test package compiles offline; creds-gated tests skip.

docker/Dockerfile:L8: 🔵 nit: `rm -f "/var/cache/apk/*"` — quoted glob never expands, so rm does nothing. Pre-existing, now inside merged RUN. Drop line (`apk add --no-cache` already skips cache) or unquote glob.

internal/notify.go:L27-28: 🔵 nit: `titleBackupsErrors` and `titleBackupsFailed` start with invisible U+FE0F before emoji. Pre-existing, copied into new consts. Strip leading U+FE0F.
