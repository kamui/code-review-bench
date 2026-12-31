## Review: refactor: resolve SonarQube findings (`jonhadfield/soba#195`)

**Verdict: Approve.** I found no regressions and nothing that must change before merge. Three suggestions and one nit are optional, and two further notes describe problems that already exist on `main`.

**Reviewed ref:** `136a4850df9aec8cf8813b27ba1533d4a17bc642` (`review-head`) against merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`. The checkout was clean before and after testing.

### Findings

1. **Optional:** `internal/notify.go:30-40`, `internal/backup.go:97-123`, `internal/backup.go:473-541` — The extracted helpers have no tests. In the credential-free suite, `backupStatusTitle`, `collectProviderBackupResults`, `createWorkingDir`, `scheduleBackups` and `runScheduledJob` all have 0% statement coverage.

   - **Why it matters:** The PR relies on "the full test suite passes" to show behaviour is unchanged, but without provider credentials that suite never runs these lines. Swapping `&&` for `||` in `backupStatusTitle`, or dropping a row from the `tokenProviders` table, would stay green, and the second would silently stop backing up a provider.
   - **Suggested fix:** Add a table test for `backupStatusTitle` covering (0,0), (0,1), (1,0) and (2,3). Add a `checkProvidersDefined` test over API-token-only, OAuth-only, both and partial Bitbucket credentials. Add a dispatch test that points each provider's API URL at an `httptest` server and asserts which providers ran.

2. **Optional:** `internal/backup.go:682-698` — `checkProvidersDefined` still avoids double-counting Bitbucket, but `count` is only ever compared with zero, so the guard has no effect.

   - **Why it matters:** The reader has to follow a pre-computed flag, two switch cases and a comment about counting, none of which can change the result. This refactor set out to reduce complexity, and here the branches can be removed rather than moved.
   - **Suggested fix:** Add `bitbucketDefined()` returning `bitbucketAPITokenDefined() || bitbucketOAuthDefined()`. Increment `count` once if it is true, and skip both Bitbucket keys in the loop. `collectProviderBackupResults` can call the same helper.

3. **Optional:** `internal/backup.go:125-138` — The new Bitbucket predicates leave a duplicate of the same two conditions in `internal/bitbucket.go:24-25`.

   - **Why it matters:** The rule for "Bitbucket is configured" still lives in two places. If one changes, a run could be dispatched to `Bitbucket()` and then rejected there, or never dispatched at all.
   - **Suggested fix:** Move both predicates into `bitbucket.go`, next to the provider they describe, and have `Bitbucket()` use them for `apiTokenComplete` and `oauth2Complete`.

4. **Nit (pre-existing):** `internal/backup.go:205`, `internal/backup.go:273` — The startup log misspells "Organisations" as "Organistations", and GitLab's LFS line uses the label `Gitlab` where its other lines use `GitLab`.

   - **Why it matters:** Keeping both was right for a PR that promises unchanged log output. The typo now lives in a single format string, so it is a one-word follow-up.
   - **Suggested fix:** Correct both strings in a separate change that says log output changes.

5. **FYI (pre-existing):** `internal/backup.go:348-365` — Setting only `GITEA_APIURL` or `SOURCEHUT_APIURL`, with no token, passes validation. In my one-shot run with only `GITEA_APIURL` set, soba ran no provider, logged "all backups failed" and returned no error, so the process would exit 0.

   - **Why it matters:** Any non-blank auth parameter counts as a configured provider, and the API URL is in that list. A cron job or Kubernetes job with a missing token would report success while backing up nothing. The base commit behaves the same way, so this is not a regression.
   - **Suggested fix:** In a follow-up, require the token itself for token providers, and return an error when a run dispatches no providers.

6. **FYI (pre-existing):** `internal/backup.go:689-698` — Partial Bitbucket credentials are never reported. With only `BITBUCKET_EMAIL` set, the error is "no providers defined". If another provider is configured, validation passes and Bitbucket is skipped without a message.

   - **Why it matters:** `checkUserAndPasswordProvider` already produces a "parameter is not defined" message for this case, but the Bitbucket switch cases bypass it, so only Azure DevOps benefits. The base commit behaves the same way.
   - **Suggested fix:** In a follow-up, when neither Bitbucket method is complete but some parameters are set, report the missing ones.

### Five axes

- **Correctness:** Behaviour matches the base in everything I compared. The order of startup checks, provider dispatch order and notification titles are all preserved.
- **Readability:** Better overall. `Run` now reads as a sequence of steps, and the startup log helpers remove real duplication.
- **Architecture:** Mostly a real reduction in complexity. The exceptions are the two Bitbucket suggestions above. `backup.go` is 774 lines, still under the 1,000-line signal.
- **Security:** No new exposure. The startup log still prints no secrets, and quoting `${TAG}` in the Dockerfile is a small improvement.
- **Performance:** No meaningful change.

### Verification

- **Build and tests:** `go build`, `go vet` and `go test ./internal/` pass. Total coverage is 37.1%, and the live-provider tests skip without credentials.
- **Base versus head:** I ran one temporary probe test, kept outside the clone, against both versions of `backup.go` and `notify.go`. All 2,107 cases matched after normalising ports, temporary paths and next-run times, and sorting validation errors whose order is random. They cover startup logs, provider validation, ntfy titles, provider dispatch, and one-shot, interval and cron runs.
- **One small log difference, from reading the code:** when the Bitbucket API token is complete, provider dispatch no longer looks up the OAuth variables. A broken `BITBUCKET_*_FILE` path for those is therefore warned about one time fewer. This is harmless.
- **Removed test:** `TestPublicGitLabRepositoryBackup2` had a body identical to `TestPublicGitLabRepositoryBackup`, so no coverage is lost.

**Not verified:**

- I did not run the condition-inversion experiment, because the task does not explicitly permit testing a disposable copy. The first finding relies on coverage instead.
- The Docker image was not built, because Docker is unavailable. I reviewed the Dockerfile by reading only.
- `golangci-lint` is not installed here, so the author's "0 issues" result is unconfirmed.
- Live provider backups were not run, and the refactored Gitea organisation assertions were only read.

### Merge recommendation

- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed
