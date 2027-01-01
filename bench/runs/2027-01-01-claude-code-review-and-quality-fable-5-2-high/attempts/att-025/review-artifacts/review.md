## Review: refactor: resolve SonarQube findings (jonhadfield/soba#195)

**Verdict: Approve.** No Critical or Required findings. Everything below is optional or informational.

**Reviewed ref:** `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`, range `main...review-head` (merge-base `c77f548cbd340d2e744da7c6d92a54372b4b900b`), 4 files, +312 / −305, one commit. `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after every command I ran.

### Context

The PR's stated goal is to clear 13 SonarQube findings without changing behaviour or log output: decompose six over-complex functions, replace three triplicated notification titles with constants, delete a duplicate test, and tidy the Dockerfile. There is no originating issue; the PR body is the spec. The packet records the PR as already merged, so this is a retrospective read.

I compared every moved block against `main` line by line. The refactor is faithful:

- **Provider dispatch** (`collectProviderBackupResults`): same providers, same order (BitBucket, Gitea, GitHub, GitLab, AzureDevOps, Sourcehut), same trigger variables.
- **Startup logging** (`display*StartupConfig`, `logProvider*`): same lines in the same order per provider, including the base's `Gitlab backup LFS` casing and the `Organistations` spelling. BitBucket's compare check moved from `strings.ToLower(x) == "refs"` to `strings.EqualFold`, which is equivalent for any realistic value.
- **`Run`**: the split into `logRequestTimeout` → `validateStartupConfig` → `createWorkingDir` → `scheduleBackups` keeps the original order of checks, error wrapping and messages; `runScheduledJob` passes the same job options in the same order and still assigns the package-level `job`.
- **`checkProvider`**: the two helpers are verbatim extractions.
- **`notify.go`**: the three title constants are byte-identical to the literals they replace (checked with `od`, including the invisible U+FE0F prefixes).
- **Tests**: `TestPublicGitLabRepositoryBackup2` was an exact duplicate of `TestPublicGitLabRepositoryBackup` on `main`; the Gitea helpers keep every assertion of the original.
- **Dockerfile**: merged `RUN`, sorted packages, quoted URL — no functional change by reading.

Two differences are not pure moves, and neither is observable: the `checkProvidersDefined` hoist (finding 2), and `collectProviderBackupResults` now short-circuits the BitBucket OAuth lookups when the API-token pair is complete, which only matters if a `*_FILE` variable points at an unreadable file (one fewer log line per run).

### Findings on this change

1. **Consider:** `internal/notify.go:31-40` (and the other extracted helpers) — the refactor's central claim, "behaviour and log output are unchanged", is not pinned by any test. No test in the package asserts a notification title or a startup-config log line, or calls `checkProvider`/`checkProvidersDefined` with a provider configured, and in the credential-free run most of the moved branches never execute: `backupStatusTitle` 0%, `collectProviderBackupResults` 0%, `scheduleBackups`/`runScheduledJob`/`createWorkingDir` 0%, `logProviderBackupsToKeep` 0%, and the `count++` arms of `checkProvidersDefined` (`backup.go:690-692`, `695-697`), `checkJustTokenProvider` (`359-361`) and the `return 1` of `checkUserAndPasswordProvider` (`390-392`) are unreached. The live tests that do reach them through `Run()` assert only `NoError` and directory contents. The gap is the same on `main` (pre-existing, not a regression), but the extraction has just made these pieces small and cheap to test offline: a table test for `backupStatusTitle` over (1,0), (1,1), (0,1), (0,0); `t.Setenv` cases for `bitbucketAPITokenDefined`/`bitbucketOAuthDefined` and for `checkProvidersDefined` with both BitBucket methods complete; and `logger` pointed at a `bytes.Buffer` to pin the `logProvider*` lines, including the deliberate `Gitlab backup LFS` casing.

2. **FYI** `internal/backup.go:685-697` — one hunk is not a pure move. `bitbucketAPITokenComplete` is now computed before the loop instead of being set when the loop happened to reach `providerNameBitBucketAPIToken`. On `main`, Go's randomised map order over `enabledProviderAuth` meant that with both BitBucket methods complete the OAuth case could run first, and `count` ended at 2 instead of 1. Only `count == 0` is ever read (line 712), so nothing observable changes and the "behaviour unchanged" claim holds; the new form just makes the existing "only count if…" comment true on every run. No action needed.

3. **Nit:** `internal/backup.go:105-114` — `tokenProviders` is a slightly misleading name: the AzureDevOps row is keyed on `envAzureDevOpsUserName`, not a token, and the name sits beside the package-level `justTokenProviders` (`constants.go:149`), which is a different set with a different meaning. `providers` with a `triggerEnvVar` field would say what the table actually holds.

4. **Nit:** `internal/backup.go:271-273` — `"GitLab"`, `"GitLab"`, `"Gitlab"` on three consecutive lines reads as a typo. It is correct — it preserves the base's `Gitlab backup LFS: true` line — but a short comment saying the casing is deliberate would stop the next reader from "fixing" it and silently changing log output.

5. **Nit:** `internal/backup_test.go:626-635` — each `case` calls `resetBackups()` and the loop then calls it again unconditionally after the `switch`. Carried over from the base, but these lines were rewritten here anyway; the two in-case calls can go.

6. **Nit:** `internal/notify.go:26-28` — the three `titleBackups*` constants are appended to a `const` block that otherwise holds only `env*` variable names. A separate `const` block keeps that block homogeneous.

### Pre-existing (present on `main`, not introduced here)

None of these block the PR; several are now easier to fix because of it.

7. **FYI (pre-existing):** `internal/backup.go:277` — `displayBitBucketStartupConfig` is gated on `envBitBucketEmail` only, so a BitBucket setup that uses OAuth (`BITBUCKET_USER`/`KEY`/`SECRET`, no email) logs no BitBucket startup config at all, even though `collectProviderBackupResults` (line 101) runs the backup. Same gate as on `main`. This PR introduced exactly the predicate needed (`bitbucketAPITokenDefined() || bitbucketOAuthDefined()`), so the fix is one line — but it changes log output, so it belongs in a follow-up rather than in a "behaviour unchanged" refactor.

8. **FYI (pre-existing):** `internal/backup.go:348-365` — `checkJustTokenProvider` counts every non-blank parameter, and `enabledProviderAuth` lists `GITEA_APIURL` and `SOURCEHUT_APIURL` alongside the tokens. Setting only `GITEA_APIURL` therefore yields `count == 1` and `checkProvidersDefined` passes, while `collectProviderBackupResults` (line 117) runs Gitea only when `GITEA_TOKEN` is set — validation succeeds and no provider runs. The new helper's doc comment describes this accurately; the older comment on `checkProvider` (lines 322-325, "0 or 1") does not. Established by reading, not executed. Identical logic on `main`.

9. **Nit (pre-existing):** `docker/Dockerfile:8` — `rm -f "/var/cache/apk/*"` quotes the glob, so the shell passes the literal path and nothing is removed; with `apk add --no-cache` there is nothing to remove anyway. The merged `RUN` keeps the line; it can simply be dropped.

10. **Nit (pre-existing):** `internal/notify.go:27-28` — both the "completed with errors" and "failed" titles start with a stray U+FE0F (variation selector) before the emoji. I checked the bytes: the new constants are identical to the three copies they replace, so the PR changes nothing here, but there is now a single place to remove it.

11. **Nit (pre-existing):** `internal/backup.go:205` — "Organistations" is misspelled. Previously in three log lines, now in one format string; correctly left alone here to keep log output unchanged.

12. **FYI (pre-existing) — question:** `internal/constants.go:156-157` — `checkProvidersDefined` intercepts both BitBucket provider names in its `switch` (`backup.go:689`, `693`) and never passes them to `checkProvider`, so the `providerNameBitBucketAPIToken` and `providerNameBitBucketOAuth` entries in `userAndPasswordProviders` are unreachable and `checkUserAndPasswordProvider` only ever runs for AzureDevOps. Should these two entries be removed, or was BitBucket meant to get the same partial-configuration errors AzureDevOps gets?

### The five axes

- **Correctness** — No regressions found. Behaviour and log output match `main` by line-by-line comparison; the only internal difference is finding 2.
- **Readability & simplicity** — Improved. `displayStartupConfig` drops from about 110 lines of nested conditionals to five calls plus four shared `logProvider*` helpers; `Run` reads as four steps. Nits 3, 4 and 6 are naming and placement.
- **Architecture** — The refactor reduces complexity rather than relocating it where it counts: five identical `if` blocks become one table, three title `switch`es become one function, and the two BitBucket predicates are now shared between validation and dispatch instead of being written out twice. The `Run` and `checkProvider` splits are closer to relocation, but they do separate orchestration from logic and each piece reads on its own. No new dependencies. "Is this provider configured?" is still answered three different ways (`enabledProviderAuth` for validation, the new table for dispatch, a per-provider guard for display), which is where pre-existing items 7 and 8 come from; a single provider descriptor would be the structural fix, but that is a behaviour-changing follow-up, not something to ask of this PR.
- **Security** — Nothing new. No secrets logged (the helpers log org lists, retention counts, compare method and LFS flags, as before). Quoting `${TAG}` in the download URL is a small hardening. The image still downloads the release tarball without a checksum check, as it did before.
- **Performance** — Neutral. Startup-only code; one fewer set of env lookups per backup run in the BitBucket short-circuit.

### Change size and description

312 added / 305 removed across four files is at the upper end of "acceptable for a single logical change", and it is one: each hunk maps to a named Sonar rule. `backup.go` grows from 729 to 774 lines and `backup_test.go` shrinks from 1016 to 989, both under the ~1000-line inspection signal. The commit message and PR body are specific and stand alone. The Dockerfile edits are independent of the Go refactor and cannot be verified by the Go suite; a separate commit would have made a revert cleaner, but that is not worth blocking on.

### Dead code

Nothing is orphaned by this change: build and vet are clean, and the removed `// nolint: nestif` directives went with the code they annotated.

```
DEAD CODE IDENTIFIED (pre-existing, see item 12):
- providerNameBitBucketAPIToken, providerNameBitBucketOAuth entries in
  userAndPasswordProviders (internal/constants.go:156-157) — never reach checkProvider
→ Safe to remove these?
```

### Verification

Author's story: `go build`, `go vet`, `golangci-lint run` (0 issues) and the full test suite pass locally.

What I ran, on the clean `136a485` checkout, offline, Go 1.26.5:

- `go build -o /dev/null ./...` — passes.
- `go vet ./...` — passes.
- `go test ./internal/ -count=1 -v -coverprofile=…` — **passes**: 24 top-level tests pass, 15 skip for lack of provider credentials, 37.1% statement coverage.

What I could not verify:

- **Live provider tests** (GitHub, GitLab, Gitea, BitBucket, AzureDevOps) skip without credentials. These are the only tests that drive `Run()` through `createWorkingDir`, `scheduleBackups` and `collectProviderBackupResults`, so the author's local run is the only execution evidence for those paths. My confidence there rests on the line-by-line comparison.
- **`golangci-lint` and SonarQube** were not run; the "13 findings resolved" claim is unverified, though the hunks do match the rules named.
- **Docker build** — Docker is unavailable, so the Dockerfile change is reviewed by reading only.
- **Condition-inversion experiment** — not performed. The run's allowance does not explicitly permit testing a mutated copy of the target, and the clone may not be modified. As a substitute I read the coverage profile: every condition this change adds or moves in `backupStatusTitle`, `collectProviderBackupResults`, `scheduleBackups`, and the `count++` arms of `checkProvidersDefined` is unexecuted offline, so an inverted condition there would stay green in a credential-free run. That is finding 1.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements
- [x] Edge cases handled (unchanged from base)
- [x] Error paths handled (unchanged from base)
- [ ] Tests cover the change adequately — see finding 1; same gap as on `main`

#### Readability
- [x] Names are clear and consistent (nits 3, 4, 6)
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
- [x] Input validated at boundaries (unchanged)
- [x] No injection vulnerabilities
- [x] Auth checks in place (n/a)
- [x] External data sources treated as untrusted (unchanged)

#### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (n/a)

#### Verification
- [x] Tests pass (offline subset; live tests skipped)
- [x] Build succeeds
- [ ] Manual verification done — Docker build and live provider runs not possible here

#### Verdict
- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed

**Merge recommendation:** Approve. The change does what it says, improves readability and removes real duplication, and I found no regression. Finding 1 (offline tests for the newly extracted helpers) is the one suggestion worth acting on, in this PR or the next.
