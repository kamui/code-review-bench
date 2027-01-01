No 🔴 bugs. Refactor is behaviour-preserving as far as checked; `go test ./internal/ -count=1` passes (live provider tests skip, Dockerfile not built).

`internal/backup.go:L276-279: 🟡 risk: `displayBitBucketStartupConfig` gates on `envBitBucketEmail` only (carried over from old code), so OAuth-only BitBucket setups (user/key/secret) log no backups-to-keep/compare/LFS config. Gate on `bitbucketAPITokenDefined() || bitbucketOAuthDefined()`, same as `collectProviderBackupResults` L101.`

`internal/notify.go:L27-28: 🔵 nit: `titleBackupsErrors` and `titleBackupsFailed` start with an orphan U+FE0F (variation selector with no base char) copied from the old literals. Strip the leading `\uFE0F` now that the strings live in one place.`

`internal/notify.go:L31: 🔵 nit: new `backupStatusTitle` has no unit test. Add table test for (1,0), (1,1), (0,1), (0,0).`

`internal/backup.go:L273: 🔵 nit: label `"Gitlab"` vs `"GitLab"` on L271-272, kept only for log parity. Use `"GitLab"`.`

`internal/backup.go:L205: 🔵 nit: `Organistations` typo now lives in one shared format string in `logProviderOrgs`; `strings.ToLower(orgs) != ""` is also a redundant lowercase. Fix to `Organisations`, compare `orgs != ""`.`

`internal/backup_test.go:L629-635: 🔵 nit: `resetBackups()` runs in both `case` arms and again after the `switch`. Drop the two per-case calls.`

`docker/Dockerfile:L8: 🔵 nit: `rm -f "/var/cache/apk/*"` quotes the glob so it never expands, and `--no-cache` leaves nothing there anyway. Drop the line from the merged `RUN`.`
