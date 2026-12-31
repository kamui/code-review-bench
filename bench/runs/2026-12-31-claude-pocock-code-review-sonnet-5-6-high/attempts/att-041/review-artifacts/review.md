# Code review: `main...review-head` (PR #195, "refactor: resolve SonarQube findings")

One commit (`136a485`), four files. The spec used is the pull-request body, as there is no linked issue.

## Standards

No documented-standard violations. The repo has no prose coding standard, and the rules in `.golangci.yml` and the Makefile are enforced by tooling, so they were skipped. All six items below are judgement calls from the smell baseline.

### 1. Possible Duplicated Code: the working directory is resolved twice

`internal/backup.go:475-478` (medium-low)

```go
workingDIR := os.Getenv(envGitWorkingDir)
if workingDIR == "" {
    workingDIR = filepath.Join(backupDIR, workingDIRName)
}
```

This is the same logic as `resolveWorkingDir` (lines 140-146), which `runProviderBackups` uses to choose the directory it cleans up. The inline copy already existed, but the diff moved it into a new `createWorkingDir` helper without reusing the function. If one changes and the other doesn't, the directory created and the directory cleaned will differ.

**Fix:** `workingDIR := resolveWorkingDir(backupDIR)`.

### 2. Possible Duplicated Code: the "set and non-empty" check is repeated

`internal/backup.go:117, 129, 137, 204, 211, 234, 249, 260, 277, 287` (low)

Most of these are some form of `v, ok := GetEnvOrFile(x); ok && v != ""`. The five new `display*StartupConfig` functions each open with the same guard. This spreads one definition of "provider configured" over many places.

**Fix:** add `func envDefined(name string) bool` and use it at these sites, including inside the two `bitbucket*Defined` helpers. Line 204's `strings.ToLower(orgs) != ""` is equivalent to `orgs != ""`.

### 3. Possible Primitive Obsession / Data Clumps: provider labels are passed as raw strings

`internal/backup.go:238-293` (low)

`"GitHub"`, `"Gitea"`, `"BitBucket"` and others are retyped on each `logProvider*` call next to the matching env var. Constants such as `providerNameGitHub` already exist in `internal/constants.go:99-106`. The literals already disagree: line 273 passes `"Gitlab"`, while lines 271-272 pass `"GitLab"`. That preserves the old log output, but it now looks like a typo someone could "fix" by accident.

**Fix:** use the `providerName*` constants where the text matches. Keep `"Azure DevOps"` and `"Gitlab"` as explicit exceptions, with a comment on the latter. A small per-provider struct of label and env var names would also work, but is probably more than this needs.

### 4. Possible Mysterious Name / misleading contract: the count is not always 0 or 1

`internal/backup.go:322-325` and `346-365` (low)

`checkProvider`'s comment says it returns "the number of fully-configured provider entries it found (0 or 1)". `checkJustTokenProvider` actually counts non-empty *parameters*. Gitea and Sourcehut each have two, so they can return 2. The behaviour is unchanged and the only caller just tests `count == 0`, but the new helper makes the mismatch with `checkUserAndPasswordProvider` (which returns 0 or 1) more visible.

**Fix:** correct the comment on `checkProvider`. Changing the count to 0 or 1 would also change behaviour for partly configured providers, so it shouldn't go into a pure refactor unexamined.

### 5. Possible Repeated Switches: the backup outcome is classified twice

`internal/notify.go:31-40` and `internal/backup.go:76-83` (low)

The new `backupStatusTitle` merges three copies of the cascade. `runProviderBackups` still has a fourth, written differently (`succeeded == 0 && failed >= 0`) but equivalent for non-negative counts. That copy predates this diff.

**Fix:** have one function return a status value, and map it to both the title and the log line.

### 6. Possible Duplicated Code in the new test helpers

`internal/backup_test.go:628-680` (low)

`assertGiteaAllOrgsBackedUp` repeats the org-two assertions from `assertGiteaOrgTwoOnlyBackedUp`, and the `path.Join(os.Getenv(envGitBackupDir), "gitea.lessknown.co.uk", …)` expression recurs throughout both. Separately, each `case` calls `resetBackups()` and it is then called again after the switch (lines 629, 632, 635). That double call predates the diff, but this was a simplification of that test.

**Fix:** add an `assertOrgRepos(t, org, repoPrefixes...)` helper and keep only the `resetBackups()` after the switch.

`docker/Dockerfile` and the title constants in `notify.go` raised no baseline smells.

## Spec

The refactor meets the spec apart from one negligible departure from "log output unchanged". There are no missing requirements and no scope creep.

### 1. The new short-circuit changes how often some warnings are logged

`internal/backup.go:101`, helpers at lines 125–138 (low, nit)

> "Behaviour and log output are unchanged."

The old `runProviderBackups` always read all five Bitbucket variables. The new `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` skips the three OAuth ones when the API token is complete.

`GetEnvOrFile` logs when a `*_FILE` path is missing, unreadable or too large (`internal/envfile.go`). With a complete API token and, say, a broken `BITBUCKET_KEY_FILE`, that warning no longer comes from this check. `Bitbucket()` still reads all five (`internal/bitbucket.go:15-21`), so it now appears once per run instead of twice. Which provider runs is unaffected.

**Fix:** call both helpers into variables before the `if`, or accept the change, since it only drops a duplicate line.

### Checked and found equivalent

- **`Run` and its new helpers:** same step order, early returns, error messages and wrapping. The trimmed backup directory is still the one passed on, the global `job` is still assigned, and scheduler options are unchanged.
- **Provider collection:** provider order, check-then-run interleaving and the nil-slice result are unchanged.
- **Startup config:** messages, order and gating match for all five providers. BitBucket compare now uses `EqualFold` instead of `ToLower ==`, which differs only for exotic Unicode input.
- **Provider checks:** `checkProvider` and `checkProvidersDefined` give the same counts and errors.
- **Log source locations:** the logger uses `Lshortfile`, so `file:line` prefixes move, and providers sharing a helper now report the same line. This is expected from the refactor and isn't counted as a finding.
- **Status titles:** byte-identical to the old strings, including the invisible variation selectors.
- **Tests:** the removed `TestPublicGitLabRepositoryBackup2` had the same body as `TestPublicGitLabRepositoryBackup`. The Gitea org assertions are kept at the same strength.
- **Dockerfile:** the merged `&&` chain still fails the build if any step fails, the package set is the same, and quoting `${TAG}` doesn't change the URL.

### Verification limits

- `go build ./...`, `go vet ./...` and `go test ./internal/ -count=1` passed. Tests needing provider credentials skipped, so the refactored Gitea assertions were compiled but not run.
- SonarQube was not run, so closure of the 13 findings is unconfirmed.
- `golangci-lint` is not installed here, so the "0 issues" claim is unchecked.
- The Dockerfile was not built, as Docker is unavailable.

---

**Summary:** Standards has 6 findings (all judgement calls); the worst is the duplicated working-directory resolution (#1). Spec has 1 finding; the worst is the dropped duplicate Bitbucket warning, a nit.
