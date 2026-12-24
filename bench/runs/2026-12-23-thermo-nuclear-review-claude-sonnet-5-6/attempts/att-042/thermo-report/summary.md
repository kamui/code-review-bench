# Thermo-nuclear review: soba#195 (`c77f548..136a485`)

No actionable findings.

I found no bugs, broken behaviour, security issues, developer-experience regressions or feature-gate leaks introduced by this change. The diff is a refactor, and the places where behaviour could have drifted hold up.

## What I checked

**`internal/backup.go`**
- Providers still run in the same order (Bitbucket, Gitea, GitHub, GitLab, Azure DevOps, Sourcehut), with the same credential conditions.
- `Run` keeps the same sequence of checks and early returns. The package-level `job` is still assigned (not shadowed) in `runScheduledJob`, so `execProviderBackups` still sees whether it is running under a scheduler.
- I ran a randomized comparison of base and head in scratch copies: 60,000 environment combinations, including `_FILE` variants, through `displayStartupConfig`, `checkProvidersDefined` and `checkProvider`. The log output and results were identical after normalizing the scratch directory path and sorting error lines. This did not exercise `Run`, scheduling or provider execution, which I checked by reading the code.
- Two internal differences have no effect on outcomes:
  - `checkProvidersDefined` can no longer count Bitbucket twice depending on map iteration order. The count is only compared with zero.
  - `collectProviderBackupResults` skips reading the OAuth variables when the API token pair is complete. `Bitbucket()` reads all five itself anyway.

**`internal/notify.go`**: the three status titles are byte-identical to the originals, including the variation selectors, and the selection logic matches in all three senders.

**`internal/backup_test.go`**: the removed `TestPublicGitLabRepositoryBackup2` had a body identical to `TestPublicGitLabRepositoryBackup`, and I found no reference to it by name. The Gitea helpers keep the same assertions and reset calls.

**`docker/Dockerfile`**: the package set and command order are unchanged, and `${TAG}` still expands inside the double quotes.

## Verification limits
- `go vet ./...` and `go test ./internal/ -count=1` pass. Tests that need provider credentials skip, so the Gitea assertions were not run against a live server.
- The Docker image was not built.
- I did not run `golangci-lint` or SonarQube, so the PR's claims about lint results and resolved findings are unverified.
