## Review: refactor: resolve SonarQube findings

No actionable findings. The review found no regressions or newly orphaned code in the changed paths.

The change extracts provider, startup, scheduling, and notification helpers, simplifies the Gitea test assertions, removes a duplicate test, and consolidates Dockerfile instructions. I reviewed correctness, readability and simplicity, architecture, security, and performance. The extracted flows retain the existing behavior apart from making Bitbucket credential counting independent of map iteration order. No new dependency is introduced.

The checkout was clean before verification and remained clean afterward. The reviewed ref was `review-head` at `136a4850df9aec8cf8813b27ba1533d4a17bc642`, matching the packet. `git diff --check main...review-head` passed.

The offline `go test ./internal/ -count=1` compiled and began running, but could not complete: `TestGithubRepositoryBackupWithMockAPI` failed because the sandbox denied the local listening socket. Provider-backed tests require unavailable credentials, and Docker was unavailable. The author reports a successful build, vet, lint, and full suite; I could not independently verify that full story here. No separate build or manual verification was performed.

The condition inversion experiment was not performed: the task does not explicitly permit testing a disposable copy in the private work directory, and the checkout must remain unchanged. Therefore the tests' ability to detect a deliberately inverted condition remains unverified.

### Verdict

**Approve** — no required changes found, subject to the verification limits above.
