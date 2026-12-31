internal/backup_test.go:L629-635: 🔵 nit: `resetBackups()` runs in both `case` branches of `TestGiteaOrgsRepositoryBackup`, then again after the `switch`. Drop the in-case calls (L629, L632).
