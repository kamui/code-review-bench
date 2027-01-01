`docker/Dockerfile:L8: 🟡 risk: quoted glob in `rm -f "/var/cache/apk/*"` never expands, apk cache stays in image. Pre-existing, but line is touched here. Unquote, use `rm -rf /var/cache/apk/*`.`

`internal/backup.go:L695: 🔵 nit: PR says behaviour unchanged, but BitBucket count now deterministic (old map-order dependent double count when OAuth iterated first). Only `count == 0` is read, so no observable effect. Fix PR text or ignore.`

`internal/backup.go:L273: 🔵 nit: "Gitlab backup LFS" label differs from "GitLab" on sibling lines. Copied from original, output unchanged. Leave, or unify together with a log change.`
