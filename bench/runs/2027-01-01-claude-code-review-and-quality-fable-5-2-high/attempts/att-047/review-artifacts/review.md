## Review: scheduler: replace pkg/apis/core/validation dependency with local const (kubernetes/kubernetes#141463)

**Verdict: Approve.** The change does what it says, builds, passes import-boss and the scheduler package tests, and has no observable runtime effect. There are no required changes. One optional test gap, one commit-message nit and two informational notes follow.

**Reviewed ref:** `review-head` at `d9cf69d74a25a209e79c7061ff86a14ab4b4b634`, range `main...review-head` (merge-base `6bb42350227f0a714f4730165e7ba622c69bd99e`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after every command. The clone was never modified.

### Context

- [x] I understand what this change does and why

The scheduler imported `k8s.io/kubernetes/pkg/apis/core/validation` only for `NoteLengthLimit`, which `truncateMessage` uses to cap `FailedScheduling` event notes. The change replaces that with a local `noteLengthLimit = 1024` and removes the matching allow-rule from `pkg/scheduler/.import-restrictions`. It is one step in removing k/k imports from `pkg/scheduler` ahead of a move to staging. The diff is 2 files, +7/−7.

### Findings

Ordered by leverage. All four are optional or informational.

1. **Optional:** `pkg/scheduler/schedule_one.go:58-61` — no test ties `noteLengthLimit` to the 1024-byte limit the API server enforces.
   - **Regression or pre-existing:** the loss of the guarantee is introduced by this change; the missing `truncateMessage` test is pre-existing. On `main` the compiler kept the two values equal, and now only the comment does.
   - **Evidence:** changing the constant to `2048` leaves `go test ./pkg/scheduler` green. The two tests that call `truncateMessage` (`schedule_one_test.go:2098`, `:5062`) compute their expected value with the function itself, and no test builds a message over 1024 bytes.
   - **Why it matters:** the stale direction the comment covers (the API limit rising) is safe. An accidental upward edit of the local value is not: `ValidateEventCreate` would reject long `FailedScheduling` events for `events.k8s.io/v1`, and nothing would fail before production.
   - **Missing test:** a `TestTruncateMessage` table test with literal expectations:
     - a 1024-byte message is returned unchanged;
     - a 1025-byte message comes back exactly 1024 bytes long and ends in `" ..."`.
   - **Constraint:** the test cannot import `validation.NoteLengthLimit`, because import-boss also checks test files under `pkg/scheduler`. A real cross-check would have to live outside that tree, for example in `test/integration/scheduler` against a real API server.

2. **Nit:** commit `d9cf69d74a2` message — the body ends with leftover conflict-resolution lines (`# Conflicts:` / `#	pkg/scheduler/schedule_one.go`). Drop them so the description stands alone in history. The subject and the rest of the body are fine.

3. **FYI (pre-existing, not introduced here):** `pkg/scheduler/schedule_one.go:857` — `truncateMessage` slices by byte (`message[:noteLengthLimit-len(suffix)]`). A message over 1024 bytes with a multi-byte UTF-8 character straddling byte 1020 is cut mid-rune, so the event note would contain invalid UTF-8. The logic is identical on `main`; this change only renamed the operand. I did not exercise this path. No action needed in this PR.

4. **FYI:** `pkg/scheduler/schedule_one.go:38` (import block) — the removal has a wider link-time effect than the diff suggests, and I checked that it is benign.
   - **What drops out:** 17 packages leave the `kube-scheduler` binary's dependency graph. They include `pkg/apis/core/validation`, `pkg/apis/core/v1`, `pkg/apis/apps`, `pkg/apis/autoscaling`, `pkg/apis/certificates`, `pkg/capabilities`, `pkg/fieldpath`, `github.com/robfig/cron/v3` and `github.com/distribution/reference`.
   - **The one with side effects:** `pkg/apis/core/v1` has an `init()` that registers core defaulting and field-label conversion funcs on the shared `k8s.io/api/core/v1.SchemeBuilder`. None of the other 16 has an `init()`.
   - **Probe result:** with the validation package linked, a scheme built at runtime via `corev1.AddToScheme` defaults a Pod (`restartPolicy="Always"`); without it, it does not. client-go's `scheme.Scheme` is unaffected either way, because it initializes first.
   - **Why it is benign:** the only runtime-built schemes linked into `kube-scheduler` that include core/v1 are the delegating authn/authz webhook schemes. They only encode and decode `TokenReview` and `SubjectAccessReview`, for which core/v1 registers no defaulters or field-label conversions.

### Correctness

- [x] Change matches spec/task requirements
- [x] Edge cases handled
- [x] Error paths handled
- [ ] Tests cover the change adequately — see finding 1 (optional; does not block)

- The value is unchanged (`1024` in both places), and `truncateMessage` behaves identically.
- No file under `pkg/scheduler/...` (including test files) or `cmd/kube-scheduler` still imports `pkg/apis/core/validation`, so removing the allow-rule is correct.
- The new comment is accurate:
  - the scheduler records through the `events.k8s.io/v1` recorder, which is the API version where `ValidateEventCreate` enforces `NoteLengthLimit`;
  - a stale local copy can only be too low, which truncates more than necessary but never produces an invalid event.

### Readability

- [x] Names are clear and consistent
- [x] Logic is straightforward
- [x] No unnecessary complexity

The rewrite also drops the local `max` variable, which shadowed the builtin. The constant's comment explains both the origin of the value and why a copy is safe.

### Architecture

- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size

- The one-line duplicated constant is a deliberate, documented trade for removing a whole dependency edge, and it tightens the import allow-list rather than loosening it.
- `schedule_one.go` is already large (over 850 lines before this change); this diff adds a net 2 lines and no logic, so no decomposition is warranted here.

**Dead code:** none identified. `validation.NoteLengthLimit` stays exported and is still used by `pkg/apis/core/validation/events.go`. Nothing else referenced the removed import rule.

### Security

- [x] No secrets in code
- [x] Input validated at boundaries
- [x] No injection vulnerabilities
- [x] Auth checks in place
- [x] External data sources treated as untrusted

No security-relevant surface changes. The truncation that keeps event notes within the API limit is preserved.

### Performance

- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

No runtime cost change. The binary links 17 fewer packages.

### Verification

- [x] Tests pass
- [x] Build succeeds
- [ ] Manual verification done — not applicable (no UI or behavior change)

The packet carries no author-side verification story, so everything below is what I ran on the clean head with the pinned Go 1.27.0 toolchain, vendored modules and no network:

| Check | Result |
|---|---|
| `go build ./pkg/scheduler/... ./cmd/kube-scheduler/...` | pass |
| `go run ./cmd/import-boss ./pkg/scheduler/...` | pass (exit 0) |
| `go list` over `./pkg/scheduler/...` imports, test imports and external-test imports | no importer of `pkg/apis/core/validation` |
| `go list -deps ./pkg/scheduler` and `./cmd/kube-scheduler` | `pkg/apis/core/validation` no longer reachable, directly or transitively |
| `go test ./pkg/scheduler -count=1` | `ok`, 29.6s |

I did not run the full Kubernetes suite, scheduler subpackage tests or integration tests; they are outside the focused-command allowance.

**Mutation experiment.** The change adds no new conditional, so I mutated the two things it touches. I used Go build overlays with the mutated copies kept in the private work directory, as the execution policy allows, so the clone was not edited.

| Mutation | Result |
|---|---|
| Invert the rewritten condition (`len(message) <= noteLengthLimit` → `>`) | caught: `TestScheduleOnePodGroup_PodGroupNotFound` panics with `slice bounds out of range [:1020] with length 59` |
| Change the new constant (`1024` → `2048`) | survives: `ok k8s.io/kubernetes/pkg/scheduler 29.7s` — this is finding 1 |

### Verdict

- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed

Merge recommendation: approve as is. The change definitely improves code health by removing a k/k dependency edge and 17 linked packages with no behavior change. Adding the boundary test from finding 1 and cleaning the commit message are worthwhile but not blocking.
