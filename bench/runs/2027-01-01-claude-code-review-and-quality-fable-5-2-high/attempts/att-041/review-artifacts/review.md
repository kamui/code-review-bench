## Review: refactor: resolve SonarQube findings (jonhadfield/soba#195)

**Verdict: Approve.** No Critical or Required findings. The refactor preserves behaviour and removes real duplication; everything below is optional.

**Reviewed ref:** `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`, range `main...review-head` (merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after the commands below.

### Context

The PR clears 13 SonarQube findings with no intended behaviour change: it splits six high-complexity functions in `internal/backup.go` into helpers, extracts the three notification titles in `internal/notify.go` into constants behind `backupStatusTitle`, deletes a duplicate test, and tidies the Dockerfile. The PR body is the only statement of intent; there is no linked issue.

### Findings

Ordered by leverage. Items 1–6 concern code this change adds or restructures; items 7–8 are defects already in the base and are labelled as such. None is a regression in behaviour.

1. **Optional:** `internal/backup.go:473-478` — `createWorkingDir` re-implements `resolveWorkingDir` (`internal/backup.go:140-146`) line for line: read `GIT_WORKING_DIR`, else join `backupDIR` with `workingDIRName`.
Why it matters: the directory `Run` creates and the directory `runProviderBackups` later cleans up are resolved by two separate copies of the same rule, so a change to one silently desynchronises create from cleanup. The duplication existed inline in `Run` on `main`; this PR moves it into a new named helper instead of removing it.
Suggested fix: replace the first four lines of the body with `workingDIR := resolveWorkingDir(backupDIR)`.

2. **Consider:** `internal/notify.go:31-40` — nothing in the offline suite executes `backupStatusTitle`, so the claim that titles are unchanged rests on reading alone.
Why it matters: the coverage profile shows 0% for `backupStatusTitle`, `collectProviderBackupResults`, `scheduleBackups`, `runScheduledJob`, `createWorkingDir` and `logProviderBackupsToKeep`; inverting any condition in them cannot fail a test without provider credentials. This gap predates the PR (the inlined switches were equally uncovered), but the extraction makes the title logic a pure function that is now trivial to pin.
Suggested fix: add a table test for `backupStatusTitle` covering `(1,0)` → succeeded, `(1,1)` → completed with errors, `(0,1)` and `(0,0)` → failed.

3. **Consider:** `internal/backup.go:105-114` — the new `tokenProviders` table is a third place that encodes which providers are enabled, alongside `enabledProviderAuth`/`justTokenProviders` in `internal/constants.go:120-158` and the five `display*StartupConfig` guards (`internal/backup.go:234,249,260,277,287`).
Why it matters: the three already disagree (Azure DevOps runs on username alone here but needs username and PAT in `checkProvider`; Sourcehut has no startup display), and the name is inexact because the Azure DevOps row is keyed on `envAzureDevOpsUserName`, not a token. The table is still an improvement on the `if` chain it replaces.
Suggested fix: rename it to something like `providersByEnableVar`, or as a follow-up hoist one package-level provider registry (name, enabling variable, run function) that the collect, display and check paths all read.

4. **Nit:** `internal/backup_test.go:626-635` — `resetBackups()` runs in each `switch` case and again immediately after the `switch`, so every iteration resets twice. Carried over from `main`, but these lines were rewritten here.
Suggested fix: drop the two in-case calls and keep the one after the `switch`.

5. **Nit:** `docker/Dockerfile:8` — `rm -f "/var/cache/apk/*"` quotes the glob, so it targets a file literally named `*` and deletes nothing; `apk add --no-cache` already leaves no cache. Pre-existing, on a `RUN` instruction this PR rewrote.
Suggested fix: delete the `&& rm -f "/var/cache/apk/*"` line.

6. **FYI:** `internal/backup.go:217-224` — I compared every log format string and guard against `main`, and "behaviour and log output are unchanged" holds apart from three edges that need no action. (a) BitBucket's compare-method log now uses `strings.EqualFold` where it used `strings.ToLower(compare) == "refs"`; these differ only for non-ASCII fold characters such as `REFſ`. (b) `collectProviderBackupResults` short-circuits, so the BitBucket OAuth variables are no longer read there when the API-token pair is complete; `Bitbucket()` reads them again regardless. (c) `checkProvidersDefined` no longer depends on map iteration order for its BitBucket count, which could be 1 or 2 on `main` when both auth methods were complete; only `count == 0` is tested, so nothing observable changes. The `backup.go:<line>` prefix from `log.Lshortfile` shifts, as it does with any edit.

7. **FYI:** `internal/backup.go:277` — pre-existing, not introduced here: `displayBitBucketStartupConfig` is gated on `BITBUCKET_EMAIL` only, so an OAuth-only BitBucket setup logs no retention, compare-method or LFS settings at startup even though the backup runs.
Suggested fix: the new helpers make this a one-line change in a follow-up: gate on `bitbucketAPITokenDefined() || bitbucketOAuthDefined()`.

8. **FYI:** `internal/backup.go:205` — pre-existing, deliberately preserved to keep log output stable: the `Organistations` typo, and the `Gitlab` label at `internal/backup.go:273` next to `GitLab` at lines 271-272. Each now lives in a single call site, so correcting it later is a one-line change.

### Axis notes

- **Correctness:** Provider order in `collectProviderBackupResults` is unchanged (BitBucket, Gitea, GitHub, GitLab, Azure DevOps, Sourcehut). `Run` keeps its step order and error wrapping. Both scheduler cases still assign the package-level `job` before `s.Start()`, which `execProviderBackups` relies on to tell one-shot from scheduled runs. The title constants are byte-identical to the old literals, including the leading U+FE0F. `TestPublicGitLabRepositoryBackup2` was an exact copy of `TestPublicGitLabRepositoryBackup` on `main`, and the Gitea assertion helpers keep every assertion.
- **Readability and architecture:** Most of the refactor reduces complexity rather than relocating it: four `logProvider*` helpers replace five copies of the same blocks, one title helper replaces three switches, `runScheduledJob` replaces two job-registration blocks, and the BitBucket predicates are shared by two callers. `checkJustTokenProvider`/`checkUserAndPasswordProvider` and the `Run` split are relocation, but each reads clearly on its own. `backup.go` grows from 729 to 774 lines and `backup_test.go` shrinks from 1016 to 989.
- **Security:** No new inputs, and no credential values are logged. Quoting the release URL in the Dockerfile is a small hardening.
- **Performance:** No hot paths are touched.
- **Dead code:** None identified; the removed `// nolint: nestif` markers and `var s gocron.Scheduler` leave nothing orphaned.
- **Change sizing:** +312/−305 in one commit, which is acceptable for a mechanical refactor. The Dockerfile edits are independent of the Go changes and could have been a separate commit.

### Verification

- `go vet ./...` from the clone root, offline: no output.
- `go test ./internal/ -count=1 -coverprofile=<tmp>/cover.out`, offline: `ok`, 37.1% of statements. Live-provider tests skip without credentials, so the `Run`-level backup paths were not exercised here.
- **Condition-inversion experiment: not performed.** The task does not explicitly permit testing a disposable copy of the checkout, and the clone may not be modified. Finding 2 substitutes the coverage profile from the unmodified head, which shows where an inversion could not be caught.
- The Docker image was not built (Docker unavailable); the Dockerfile was reviewed by reading only.
- The author reports `go build`, `go vet`, `golangci-lint run` and the full suite passing locally. I did not run `golangci-lint`.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements
- [x] Edge cases handled
- [x] Error paths handled
- [ ] Tests cover the change adequately — see finding 2; the gap predates the PR

#### Readability
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [x] No unnecessary complexity

#### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size

#### Security
- [x] No secrets in code
- [x] Input validated at boundaries
- [x] No injection vulnerabilities
- [x] Auth checks in place
- [x] External data sources treated as untrusted

#### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

#### Verification
- [x] Tests pass (offline; live-provider tests skip)
- [x] Build succeeds (Go packages compile under `go vet` and `go test`; Docker image not built)
- [ ] Manual verification done — not performed

#### Verdict
- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed
