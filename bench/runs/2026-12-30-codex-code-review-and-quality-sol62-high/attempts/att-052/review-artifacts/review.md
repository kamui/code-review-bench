## Review: soba #195 — refactor: resolve SonarQube findings

### Context

Reviewed `main...review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`. The PR aims to clear 13 SonarQube findings while preserving backup behavior and log output.

### Findings

**FYI** `internal/backup.go:101` — With valid API credentials and a missing `BITBUCKET_SECRET_FILE`, `||` now skips the OAuth lookup during provider selection. `Bitbucket()` still reads both credential sets, so each backup logs the missing file once instead of twice. Authentication still succeeds. Document the reduced logging in the PR description, or evaluate both predicates before combining them if exact log parity is required.

### Five-axis review

- **Correctness** — Provider order, validation errors, interval and cron options, and notification titles match the base. The removed GitLab test was identical to the retained test. The Gitea helpers preserve the directory, count and prefix assertions.
- **Readability** — Early returns make each provider’s startup settings easier to follow. The Gitea assertions now name the expected outcomes.
- **Architecture** — The provider table replaces five repeated dispatch branches. Scheduling and notification code each share one implementation of previously duplicated logic. No new dependencies or orphaned helpers surfaced.
- **Security** — The Dockerfile quotes the release URL and retains the HTTPS restriction. The refactor introduces no new credential output.
- **Performance** — Provider calls remain sequential with the same number of backups. The Gitea prefix checks reuse the directory listings.

### Verification

`git status --short` was empty before and after testing. `git rev-parse HEAD` matched the pinned PR head. `git diff --check` passed.

Four focused tests passed for request timeout, interval formatting, missing providers and missing backup directory configuration. The GitLab and Gitea integration tests skipped for missing credentials. The broader `go test ./internal/ -count=1` run stopped at `httptest.NewServer` in `internal/github_mock_test.go:44` because the sandbox blocked the listener.

The author reports a passing build, vet, lint and full suite. I verified package compilation through the test run. Standalone build, vet, lint, SonarQube and Docker checks remain unverified here. The execution policy permits tests only from the read-only clone, so I could not run the condition inversion experiment on a disposable copy.

### Verdict

**Approve** — Ready to merge. The shared helpers reduce duplication, and the change in diagnostic frequency is nonblocking.
