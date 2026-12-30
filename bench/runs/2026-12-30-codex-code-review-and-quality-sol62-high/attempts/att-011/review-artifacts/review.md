## Review: soba #195 — refactor: resolve SonarQube findings

**Verdict: Approve** — Ready to merge. The refactor simplifies provider dispatch and scheduling. The only observed behavior change removes a duplicate diagnostic.

### Findings

**Nit:** `internal/backup.go:101` Preserve Bitbucket credential diagnostics (logging regression). With valid API credentials and a missing `BITBUCKET_USER_FILE`, `||` skips the OAuth lookup during provider selection. `Bitbucket` still reads the file, so the error appears once per backup instead of twice. This changes the promised log output without affecting provider selection. Evaluate both predicates into local booleans before combining them, or document the reduced logging in the PR description.

**Optional:** `internal/backup.go:473` Reuse the working-directory resolver (pre-existing duplication). The extracted `createWorkingDir` carries forward the base’s duplicate working-directory selection. If the default changes in only one place, startup could create a different directory from the one backup cleanup resolves. Use `workingDIR := resolveWorkingDir(backupDIR)` at lines 475–478 to share the existing path rule.

### Five-axis review

- **Correctness.** Provider order, interval precedence, immediate interval starts, cron options and shutdown handling match the base. Computing Bitbucket API completeness before map iteration makes counting deterministic when both methods are configured. The GitLab test was an exact duplicate. The Gitea helpers retain the directory, count and prefix assertions.
- **Readability.** The startup helpers make validation order and provider-specific logging easier to follow.
- **Architecture.** Telegram, ntfy and Slack now share one status decision, including the existing failure title for zero successes and zero failures. No newly orphaned code or dependency changes surfaced.
- **Security.** The Dockerfile quotes the release URL and retains the HTTPS restrictions. The Go changes introduce no new credential output.
- **Performance.** Provider calls remain sequential with the same invocation counts. The Gitea test scans at most two entries per prefix after checking directory lengths.

### Verification

Verified a clean `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642` before testing and after review. Compared `main...review-head` against `c77f548cbd340d2e744da7c6d92a54372b4b900b`. `git diff --check`, `go build ./...` and `go vet ./internal/` passed.

The offline internal suite stopped in `TestGithubRepositoryBackupWithMockAPI` while starting its local HTTP fixture. `go test ./internal/ -count=1 -skip '^TestGithubRepositoryBackupWithMockAPI$'` passed. Live provider tests lacked credentials. Docker and SonarQube verification were unavailable. The execution policy did not authorize testing a disposable copy, so I skipped condition inversion.
