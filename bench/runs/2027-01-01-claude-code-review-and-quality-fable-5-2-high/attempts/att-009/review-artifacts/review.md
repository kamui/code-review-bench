## Review: refactor: resolve SonarQube findings (`jonhadfield/soba#195`)

**Verdict: Approve.** No Critical or Required findings. I found no regression in the range `main...review-head`; every item below is optional, informational, or already present on `main`.

**Reviewed ref:** `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`, against merge-base `main` at `c77f548cbd340d2e744da7c6d92a54372b4b900b`. Before running anything, `git status --short` was empty and `git rev-parse HEAD` matched the PR head; both still held after the test run.

### Context

The PR clears 13 SonarQube findings without intending any behaviour change:

- **`internal/backup.go`**: `runProviderBackups`, `displayStartupConfig`, `checkProvider`, `Run` and `checkProvidersDefined` are split into helpers.
- **`internal/notify.go`**: three copies of the status-title switch become `backupStatusTitle` plus three constants.
- **`internal/backup_test.go`**: one duplicate test is removed and `TestGiteaOrgsRepositoryBackup` gets assertion helpers.
- **`docker/Dockerfile`**: two `RUN` instructions are merged, apk packages sorted, and the download URL quoted.

The PR body's claim is "Behaviour and log output are unchanged". I checked that claim line by line against `main`; it holds apart from the three benign differences listed in finding 3.

### What I verified

- **Tests:** `go test ./internal/ -count=1 -v -coverprofile=…` on the head, offline: 24 pass, 15 skip for lack of provider credentials, 0 fail, 37.1% statement coverage.
- **Static checks:** `go vet ./...` exits 0 and `gofmt -l internal/` prints nothing.
- **Notification titles:** the three title constants are byte-identical to the literals they replace on `main`.
- **Removed test:** the body of `TestPublicGitLabRepositoryBackup2` on `main` is identical to `TestPublicGitLabRepositoryBackup`, so its removal loses no coverage.
- **Provider order:** `collectProviderBackupResults` runs providers in the same order as before (BitBucket, Gitea, GitHub, GitLab, Azure DevOps, Sourcehut).
- **`Run` sequencing:** the order of checks, the error messages and wrapping, and the gocron job options are the same as on `main`.

Not verified:

- **Dockerfile:** Docker is unavailable, so the image was not built. The change was reviewed by reading only.
- **`golangci-lint`:** not run; it is outside this run's command allowance.
- **Live provider tests:** all 15 skipped, including `TestGiteaOrgsRepositoryBackup`, whose assertions this PR rewrote. The new `assertGitea*` helpers compiled but did not execute.
- **Condition-inversion experiment (skill Step 2):** not performed. The run does not explicitly permit testing a disposable copy and the clone must not be modified. In its place, finding 1 uses the coverage profile from the single permitted test run; its statements about which mutations would survive are predictions from coverage and reading, not experimental results.

### Findings

Ordered by leverage. None is a regression introduced by this change.

#### 1. `internal/backup.go:97-123` — refactored paths are not exercised without credentials (gap exists on `main`; not a regression)

**Consider:** Add unit tests that pin the behaviour this refactor promises to preserve. On head `136a485` the offline suite executes 0% of `collectProviderBackupResults` (`backup.go:97`), `logProviderBackupsToKeep` (`backup.go:210`), `createWorkingDir` (`backup.go:473`), `scheduleBackups` (`backup.go:491`), `runScheduledJob` (`backup.go:525`) and `backupStatusTitle` (`notify.go:31`). It also never reaches the `count++` branches at `backup.go:690-692` and `backup.go:695-697`. No test in the package asserts on log output, so "log output unchanged" rests on reading alone.

By coverage, swapping `&&` for `||` in either case of `backupStatusTitle` (`notify.go:33`, `notify.go:35`) cannot fail any test, with or without credentials: no test configures an ntfy, Slack or Telegram channel, and none asserts on a title. Dropping the negation in `bitbucketOAuthDefined() && !bitbucketAPITokenComplete` (`backup.go:695`) stays green offline; only the live BitBucket OAuth test would catch it. By contrast, dropping the negation in `ghOrgsExists && !githubTokenExists` (`backup.go:452`) should be caught by `TestGitHubEnvs`.

*Why it matters:* a behaviour-preserving refactor of startup validation, scheduling and notification titles currently has no offline safety net, so the next edit to these helpers can change behaviour silently.

*Suggested fix:* the extraction makes the missing cases cheap. Add a three-row table test for `backupStatusTitle` covering `(1,0)`, `(1,1)` and `(0,1)`. Add `t.Setenv` tests for `checkProvidersDefined` with OAuth-only BitBucket credentials, with both BitBucket methods, and with partial Azure DevOps credentials. For the `logProvider*` helpers, point `logger` at a buffer and assert the emitted lines.

#### 2. `internal/backup.go:474-478` — `createWorkingDir` re-implements `resolveWorkingDir` (duplication exists on `main`; carried into the new helper)

**Optional:** The new `createWorkingDir` computes the working directory with the same logic as the existing `resolveWorkingDir` at `backup.go:140-146`: read `GIT_WORKING_DIR`, else join the backup directory with `workingDIRName`. On `main` this was inline in `Run`; the extraction is the natural moment to reuse the canonical helper.

*Why it matters:* the directory created at startup and the directory cleaned up after each run (`backup.go:52-57`) must resolve identically, and two copies can drift.

*Suggested fix:* replace lines 474-478 with `workingDIR := resolveWorkingDir(backupDIR)`. The same applies to `bitbucket.go:15-25`, which still inlines the credential-completeness checks that `bitbucketAPITokenDefined` and `bitbucketOAuthDefined` now own; that file is outside this diff, so treat it as a follow-up.

#### 3. `internal/backup.go:101` — three places where behaviour is not strictly identical to `main` (all benign)

**FYI** The "unchanged" claim holds for every realistic configuration. For the record, these are the only differences I found:

- **`backup.go:101`:** `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` short-circuits, where `main` read all five BitBucket variables eagerly. `GetEnvOrFile` logs when a `*_FILE` path is missing or unreadable (`envfile.go:35-39`). So with complete API-token credentials plus a broken `BITBUCKET_USER_FILE`, `BITBUCKET_KEY_FILE` or `BITBUCKET_SECRET_FILE`, this call site no longer emits that warning. `Bitbucket()` still reads the variables and logs it (`bitbucket.go:19-21`).
- **`backup.go:219`:** BitBucket's compare-method log used `strings.ToLower(compare) == compareTypeRefs` on `main` and now shares `strings.EqualFold` with the other providers. The two agree for all ASCII input.
- **`backup.go:685-697`:** on `main`, whether "both BitBucket methods complete" counted as 1 or 2 depended on Go's randomised iteration over `enabledProviderAuth`. Hoisting `bitbucketAPITokenDefined()` makes it always 1. `count` is only compared with 0 (`backup.go:712`), so nothing observable changes; the new form is simply deterministic.

The `backup.go:NNN` prefix that `log.Lshortfile` adds to each line also shifts, as it does with any edit to this file.

*Why it matters:* the PR's safety rests on the equivalence claim, so its exact limits should be on record.

*Suggested fix:* none needed.

#### 4. `internal/backup.go:273` — `"Gitlab"` label looks like a typo but is load-bearing (text exists on `main`)

**Nit:** `logProviderBackupLFS("Gitlab", envGitLabBackupLFS)` passes a different casing from the two `"GitLab"` calls directly above it. That faithfully preserves the old `Gitlab backup LFS: true` line, but in the new form it reads as a mistake.

*Why it matters:* a later "obvious" fix would silently change log output that someone may be matching on.

*Suggested fix:* either add a short comment saying the casing is kept for log compatibility, or normalise it to `"GitLab"` deliberately and say so in the PR. The same choice applies to the `Organistations` spelling, which now lives in one place at `backup.go:205`.

#### 5. `internal/backup.go:105` — `tokenProviders` holds an entry that is not gated on a token

**Nit:** The table is named `tokenProviders`, but the Azure DevOps row at `backup.go:112` is gated on `envAzureDevOpsUserName`.

*Why it matters:* the name suggests every row is keyed on a token variable, which makes the Azure row look wrong.

*Suggested fix:* rename the slice to something like `gatedProviders`, and the field `envVar` to `gateEnvVar`.

#### 6. `internal/backup_test.go:626-635` — redundant `resetBackups()` calls in the rewritten switch (redundancy exists on `main`)

**Nit:** Each `case` ends with `resetBackups()` and line 635 then calls it again unconditionally. With the per-case call removed, both arms are single assertion calls.

*Why it matters:* the rewritten lines keep a double reset that obscures how small the loop body now is.

*Suggested fix:* drop lines 629 and 632 and keep the call at line 635.

#### 7. `internal/backup.go:277` — startup config is not shown for OAuth-only BitBucket or for Sourcehut (defect exists on `main`; preserved, not introduced)

**FYI** `displayBitBucketStartupConfig` returns early unless `BITBUCKET_EMAIL` is set. A BitBucket setup using only the OAuth method (`BITBUCKET_USER`, `BITBUCKET_KEY`, `BITBUCKET_SECRET`) is backed up (`backup.go:101`) but logs no retention, compare-method or LFS lines at startup. `displayStartupConfig` (`backup.go:190-200`) has no Sourcehut section at all.

*Why it matters:* operators using those configurations get no startup confirmation of their settings.

*Suggested fix:* in a follow-up, since it changes log output: gate on `bitbucketAPITokenDefined() || bitbucketOAuthDefined()`, which this PR makes available.

#### 8. `docker/Dockerfile:8` — quoted glob makes the cache cleanup a no-op (exists on `main`)

**Nit:** `rm -f "/var/cache/apk/*"` quotes the glob, so the shell looks for a file literally named `*` and removes nothing. It is also redundant, because `apk add --no-cache` leaves no cache behind.

*Why it matters:* the line reads as cleanup but does nothing, in a `RUN` instruction this PR rewrote for hygiene.

*Suggested fix:* delete the `&& rm -f "/var/cache/apk/*"` line.

#### 9. `internal/notify.go:27-28` — stray leading U+FE0F in two title constants (exists on `main`)

**Nit:** `titleBackupsErrors` and `titleBackupsFailed` begin with an invisible variation selector (bytes `EF B8 8F`) before the emoji; `titleBackupsSucceeded` does not. The bytes are carried over unchanged from `main`.

*Why it matters:* the character is invisible in review and is sent in the Telegram text, the Slack title and the ntfy `Title` header.

*Suggested fix:* drop the leading selector now that the literal lives in one place. This changes notification bytes, so note it in the PR if you take it.

### Axis summary

- **Correctness:** no defect found. Control flow, error messages, provider order and scheduler options match `main`, with the benign exceptions in finding 3.
- **Readability:** improved. The five per-provider display blocks collapse onto four shared `logProvider*` helpers, and `Run` now reads as four steps. Names are clear apart from finding 5.
- **Architecture:** the refactor reduces complexity rather than relocating it. Three copies of the title switch become one, and the two inline copies of the BitBucket completeness checks in `backup.go` become two shared helpers. `backup.go` grows from 729 to 774 lines and `backup_test.go` shrinks to 989, both under the ~1000-line signal. One near-duplicate of a canonical helper remains (finding 2).
- **Security:** nothing introduced. The startup loggers are only passed non-secret variables, and quoting `${TAG}` in the Dockerfile is a small hardening.
- **Performance:** no impact; everything touched is startup or once-per-run code.

### Change size and description

The diff is +312 / −305 across four files, within the "acceptable if a single logical change" band. It is mostly mechanical extraction with no feature work mixed in. The Dockerfile edit is independent of the Go refactor and could have been its own change, but it is three lines. The commit title and body state what changed and why.

### Dead code

- **Introduced by this change:** none. Every new helper has a caller, and the four `// nolint: nestif` directives went away with the nesting they excused.
- **Already on `main`, untouched here:** `resetGlobals()` at `backup_test.go:192-195` is an empty stub with 19 remaining call sites. Worth a separate decision on removing it.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements
- [x] Edge cases handled
- [x] Error paths handled
- [ ] Tests cover the change adequately — gap exists on `main`; see finding 1

#### Readability
- [x] Names are clear and consistent — one nit, finding 5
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
- [x] Auth checks in place — not applicable to this change
- [x] External data sources treated as untrusted

#### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints — not applicable

#### Verification
- [x] Tests pass — 24 pass, 15 skip, 0 fail on `136a485`, offline
- [x] Build succeeds — `go vet ./...` exits 0; Docker image not built
- [ ] Manual verification done — not possible here: no credentials, no Docker, no mutation run

#### Verdict
- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed

**Merge recommendation:** approve and merge. The change improves code health and I found no regression. Finding 1 is the one worth acting on soon, in this PR or the next one to touch these helpers.
