# Code review: `main...review-head` (136a485, "refactor: resolve SonarQube findings")

## Standards

There are no hard violations of a documented standard. All seven findings are judgement calls: one medium and six low. The only documented standards are tool configuration (`.golangci.yml`, `sonar-project.properties`, the Makefile and the lint and Sonar workflows), and tool-enforced rules are left to CI. `golangci-lint`, `gofumpt` and `goimports` are not installed here, so lint and format checks were not run. `internal/notify.go` and `docker/Dockerfile` have no findings.

### S1. Duplicated Code: `createWorkingDir` repeats `resolveWorkingDir`
**Where:** `internal/backup.go:473-487`, compared with `:140-146`. **Judgement call, medium.**
```go
workingDIR := os.Getenv(envGitWorkingDir)
if workingDIR == "" {
    workingDIR = filepath.Join(backupDIR, workingDIRName)
}
```
**Why it matters:** startup creates the directory using this copy, while each backup run cleans up the path returned by `resolveWorkingDir`. If one rule changes and the other doesn't, the two paths diverge. The inline copy predates this change, but the extraction into its own function was a chance to remove it.

**Fix:** `workingDIR := resolveWorkingDir(backupDIR)`.

### S2. Duplicated Code: the "variable is set and non-empty" check
**Where:** `internal/backup.go:117, 234, 249, 260, 277, 287`, with variants at `:129` and `:137`. **Judgement call, low.**
```go
if giteaToken, exists := GetEnvOrFile(envGiteaToken); !exists || giteaToken == "" {
```
**Why it matters:** the same test is written out for every provider, in both the run path and the display path, so a change to what counts as "configured" has to be made in each place.

**Fix:** add `envNonEmpty(envVar string) bool` and call it from all of these.

### S3. Duplicated Code and Mysterious Name: BitBucket has a second definition of "configured"
**Where:** `internal/backup.go:277`. **Judgement call, low.**
```go
if bbUser, exists := GetEnvOrFile(envBitBucketEmail); !exists || bbUser == "" {
```
**Why it matters:** the diff adds `bitbucketAPITokenDefined()` and `bitbucketOAuthDefined()` but does not use them here. A user with only OAuth credentials gets backups but no BitBucket startup config in the log. That behaviour predates this change. `bbUser` also holds the email, not the user.

**Fix:** gate on `!bitbucketAPITokenDefined() && !bitbucketOAuthDefined()`. This changes log output, and it requires a full credential set rather than just the email.

### S4. Shotgun Surgery: another local list of providers
**Where:** `internal/backup.go:105-114`. **Judgement call, low.**
```go
tokenProviders := []struct {
    envVar string
    run    func(string) *ProviderBackupResults
}{
    {envGiteaToken, Gitea},
    {envGitHubToken, GitHub},
    ...
```
**Why it matters:** adding a provider means editing this table, `enabledProviderAuth` and `justTokenProviders` or `userAndPasswordProviders` in `constants.go`, and `displayStartupConfig`.

**Fix:** over time, keep one provider descriptor (name, gating variables, run function, display settings) next to `enabledProviderAuth`.

### S5. Data Clumps: `(label, envVar)` with repeated label literals
**Where:** `internal/backup.go:238-293`. **Judgement call, low.**
```go
logProviderBackupsToKeep("GitLab", envGitLabBackups)
logProviderCompareMethod("GitLab", envGitLabCompare)
logProviderBackupLFS("Gitlab", envGitLabBackupLFS)
```
**Why it matters:** retyping the label on every call lets it drift, as "GitLab" and "Gitlab" do here. The inconsistency is carried over from the old log strings.

**Fix:** bind the label once per provider. Changing "Gitlab" to "GitLab" would alter log output, so it belongs outside a behaviour-preserving refactor.

### S6. Mysterious Name: the name and comment of `collectProviderBackupResults`
**Where:** `internal/backup.go:95-97`. **Judgement call, low.**
```go
// collectProviderBackupResults runs a backup for each provider with complete
// credentials and returns the per-provider results.
```
**Why it matters:** "collect" reads like gathering existing results, but the function performs the backups. "Complete credentials" is only true for BitBucket. Azure DevOps is gated on the username alone, not the PAT. Gitea and Sourcehut are gated on the token alone, although `enabledProviderAuth` also lists an API URL for each.

**Fix:** rename it to something like `runConfiguredProviderBackups`, and say it runs each provider whose primary variable is set.

### S7. Duplicated Code in the refactored Gitea test
**Where:** `internal/backup_test.go:626-636` and `:654-672`. **Judgement call, low.**
```go
case sobaOrgTwo:
    assertGiteaOrgTwoOnlyBackedUp(t)
    resetBackups()
case "*":
    assertGiteaAllOrgsBackedUp(t)
    resetBackups()
}

resetBackups()
```
**Why it matters:** `resetBackups()` runs twice on every iteration. This predates the change but survived the cleanup. The two new helpers also rebuild `path.Join(os.Getenv(envGitBackupDir), "gitea.lessknown.co.uk", org)` repeatedly.

**Fix:** keep only the call after the `switch`, and add a small `giteaOrgDir(org)` helper.

## Spec

The spec is the pull request body. There are no high or medium issues, nothing missing and no scope creep. There are two low findings.

### P1. Log output can differ in one edge case
**Where:** `internal/backup.go:101` (`collectProviderBackupResults`). **(c) implemented but looks wrong, low.**

**Spec:** "Behaviour and log output are unchanged."

**Why it matters:**
- The old `runProviderBackups` always read all five BitBucket variables with `GetEnvOrFile` before testing either authentication method.
- The new `bitbucketAPITokenDefined() || bitbucketOAuthDefined()` short-circuits, so the OAuth variables are no longer read when the API token pair is complete.
- `GetEnvOrFile` logs on failure (`internal/envfile.go:33-41`). Suppose the email and API token are set, and `BITBUCKET_USER_FILE`, `_KEY_FILE` or `_SECRET_FILE` points to a missing or unreadable file. The old code logged `file … does not exist` (or `error opening file …`) from this function on every backup run; the new code does not.
- Which providers get backed up is unchanged.

**Fix:** if exact parity matters, assign both helper results to variables before the `if`. Otherwise, note the difference in the PR body.

### P2. The refactor probably adds a new duplicated-literal finding
**Where:** `internal/backup.go:291-293`. **(c) implemented but looks wrong, low, unconfirmed.**

**Spec:** "Fixes all 13 open SonarQube findings on current code" / "**Duplicated literals (go:S1192)**"

**Why it matters:** `"Azure DevOps"` now appears three times as a standalone literal. Before, it was only part of longer, distinct format strings. Three occurrences is, as far as the reviewer knows, the default S1192 threshold, so the PR may trade the old findings for a new one. Sonar could not be run here.

**Fix:** add a display-label constant such as `providerLabelAzureDevOps = "Azure DevOps"`. The existing `providerNameAzureDevOps` is `"AzureDevOps"` (no space), so using it would change the log output.

_Note added at aggregation:_ `"GitHub"`, `"Gitea"` and `"BitBucket"` are also repeated three or more times as label arguments, so if P2 holds, check those too.

### Checked and matching the spec
- **Startup config logs:** messages, order and conditions match for all five providers, including the lowercase-"l" `Gitlab backup LFS`. The BitBucket compare check moved from `ToLower == "refs"` to `EqualFold`, which differs only for exotic Unicode input.
- **`Run`:** the order of side effects, early returns, error wrapping, use of the trimmed backup directory, scheduler options and assignment to the global `job` are preserved.
- **`checkProvider` and `checkProvidersDefined`:** counting and error text are unchanged. The BitBucket count no longer depends on map iteration order, but it is only compared with zero.
- **Tests:** the Gitea org assertions are equivalent and none are weakened. The removed `TestPublicGitLabRepositoryBackup2` was identical to `TestPublicGitLabRepositoryBackup`.
- **Status titles:** byte-identical to the old strings, with the same selection conditions.
- **Dockerfile:** same package set and command order, and `${TAG}` still expands inside the double quotes.

### Verification limits
`go vet ./...` and `go test ./internal/ -count=1` passed offline; tests that need provider credentials skip. The "`golangci-lint run` (0 issues)" claim and the Sonar findings are unverified, and the Docker image was not built.

---

**Summary:** Standards: 7 findings (0 hard violations), worst is S1, the duplicated working-directory resolution (medium). Spec: 2 findings (both low), worst is P1, the edge-case change in log output despite the "unchanged" claim.
