## Review: grpc: Hold mutex while calling resetTransport to prevent concurrent connection attempts (grpc/grpc-go#7390)

**Verdict: Approve.** The fix is correct and closes the race it describes. There are no required changes and no regressions; the three comments below are two optional suggestions and one pre-existing observation.

**Reviewed ref:** `review-head` at `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6`, range `main...review-head` (merge-base `daab56344e612097fd50c46c433de5d9b6013837`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after every command. The clone was not modified.

### Context

- [x] I understand what this change does and why

`addrConn.connect()` checked `ac.state == Idle` under `ac.mu`, released the lock, and then `resetTransport()` re-acquired it before setting `Connecting`. Two `connect()` calls could both pass the idle check in that gap and both dial, leaving one transport orphaned (issue #7365, seen as a 0.4% flake in `Test/AuthorityRevive`).

The change renames `resetTransport` to `resetTransportAndUnlock`, removes its own `ac.mu.Lock()`, and has both callers (`connect` and `updateAddrs`) keep the lock across the call. The idle check and the move to `Connecting` are now one critical section.

### Findings

Ordered by leverage. None is a regression introduced by this change.

1. **Consider:** `clientconn.go:922` — the fix ships without a regression test, and the existing suite will not reliably notice if the critical section is split again.
   - **Why it matters:** the only test known to observe the bug is `Test/AuthorityRevive`, which failed 399 times in 100000 on the base per the issue. A future refactor that reintroduces the gap would come back as a rare flake, not a red build.
   - **Suggested fix:** add a test in `test/` with a custom balancer that calls `sc.Connect()` many times on one IDLE SubConn and a `WithContextDialer` that counts dials and blocks; assert exactly one dial.
   - **Evidence:** I ran that shape as a scratch module outside the clone (200 `Connect()` calls per channel, 300 channels, `-race`) and it passes at head. I did not run it against the base, so I have not shown that it fails there.

2. **Consider:** `clientconn.go:983-996` — `updateAddrs` now returns with `ac.mu` still locked and relies on the goroutine started by `go ac.resetTransportAndUnlock()` to release it.
   - **Correctness:** this is safe. `sync.Mutex` may be unlocked from another goroutine, and everything the new goroutine does before its first `Unlock` (`:1235-1262`) is non-blocking; `updateConnectivityState` only does an unbounded `serializer.Schedule` put.
   - **What changed silently:** the deferred `ac.transport.GracefulClose()` at `:986` used to run after the unlock. It now runs while the lock is still held, so `GracefulClose` → `onClose` → `ac.mu.Lock()` blocks, holding the old transport's `t.mu`, until the new goroutine is scheduled and unlocks. The comment at `:983-984` still reads as if the `defer` is what puts that call after the unlock.
   - **Lock hold time:** `ac.mu` is documented at `:1181-1184` as being on the RPC path. Its hold time on this path now includes goroutine start latency. I expect that to be microseconds; I did not measure it.
   - **Suggested fix (minimal):** add a comment at `:996` saying the lock is handed to the new goroutine and that the deferred `GracefulClose` waits on it.
   - **Suggested fix (structural):** split the function into a locked half that callers run inline (read `ac.ctx`, compute the deadline, set `Connecting`) and an unlocked half that dials. `updateAddrs` can then unlock before returning and start only the dial half in the goroutine, which removes both the cross-goroutine unlock and the `AndUnlock` contract.

3. **FYI** (pre-existing, not introduced here): `clientconn.go:990-996` — calling `updateAddrs` with an empty list on a CONNECTING or READY addrConn leaves it in CONNECTING indefinitely.
   - **Mechanism:** the state is set to `Idle` at `:991`, then `resetTransportAndUnlock` sets `Connecting` at `:1261`. `tryAllAddrs` with zero addresses returns `nil` (`:1311`, `:1341`), which is treated as success, so nothing moves the state again.
   - **Scope:** the base has the same sequence. This is from reading the code; I did not execute it. No action is needed in this PR.

### Correctness

- [x] Change matches spec/task requirements
- [x] Edge cases handled
- [x] Error paths handled
- [ ] Tests cover the change adequately (finding 1)

- **Lock balance:** every path through `resetTransportAndUnlock` releases the lock exactly once before any blocking work: the cancelled-context return at `:1236-1238` and the main path at `:1262`. All later `Lock`/`Unlock` pairs in the function are unchanged.
- **`connect()`:** the `Shutdown` and non-`Idle` returns at `:907-920` still unlock themselves; only the idle path hands the lock on. The only caller is `go acbw.ac.connect()` at `balancer_wrapper.go:276`, which holds no `ac.mu`.
- **`updateAddrs`:** the three early returns at `:950`, `:960` and `:971` still unlock themselves. Holding the lock into the goroutine also closes two smaller gaps on this path: a second attempt starting after the empty-list `Idle` update, and a brief `Ready` state with a nil transport.
- **Cancelled context:** the early return leaves the state unchanged rather than `Connecting`. `ac.ctx` is only cancelled by `tearDown` (state already `Shutdown`), by `updateAddrs` (which replaces it under the same lock), or by channel close, so this is not reachable in a way that strands an IDLE addrConn on a live channel.
- **Earlier review thread:** the doc comment requested by `dfawley` is present at `:1231-1233`. The naming follows the existing `updateResolverStateAndUnlock` at `clientconn.go:728`.

### Readability

- [x] Names are clear and consistent
- [x] Logic is straightforward
- [x] No unnecessary complexity

The cross-goroutine handoff in `updateAddrs` is the one non-obvious spot (finding 2).

### Architecture

- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size

`clientconn.go` is 1838 lines, well past the ~1000-line inspection signal, but that predates this change, which shrinks it by one line (+6 / −7).

### Security

- [x] No secrets in code
- [x] Input validated at boundaries
- [x] No injection vulnerabilities
- [x] Auth checks in place
- [x] External data sources treated as untrusted

Not applicable in substance: the change only moves lock boundaries and touches no input, credential or trust-boundary code.

### Performance

- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints

The only performance-relevant effect is the slightly longer `ac.mu` hold in `updateAddrs` (finding 2). The `connect()` path holds the lock for the same work as before, minus one unlock/lock pair.

### Verification

- [x] Tests pass
- [x] Build succeeds
- [x] Manual verification done (if applicable)

**Author's story:** `Test/AuthorityRevive` no longer flakes in 100000 attempts with the change, against 399 failures in 100000 on the base. That is a sound before/after comparison for this bug. No test was added.

**My runs** (all on clean head `76ef33f4`, offline, Go 1.26.5):

| Command | Result |
| --- | --- |
| `go build .` and `go vet .` | clean |
| `go test -race -count=1 .` | ok (13.8s) |
| `go test -race -count=300 -run 'Test/AuthorityRevive' ./xds/internal/xdsclient/tests` | ok (39.2s) |
| `go test -race -count=1 -run 'Test/(PickFirst\|SubConn\|RoundRobin_AddressesRemoved\|AddressesRemoved)' ./test` | ok (6.6s) |
| Scratch module outside the clone: concurrent `Connect()` dials once | ok (7.4s) |

- The 300 runs of `Test/AuthorityRevive` are not discriminating on their own: at the base's 0.4% failure rate, about 30% of such batches would pass anyway. The author's 100000-run figure carries that claim.
- The `./test` subset exercises the `updateAddrs` goroutine path through `pick_first` (`balancer/pickfirst/pickfirst.go:169`).
- The full grpc-go suite was not run; only focused packages fit the allowance.

**Condition-inversion experiment: not performed.**
- The change adds no conditional to invert. The equivalent mutation is restoring the unlock/lock gap in `clientconn.go`.
- That needs an edited copy of the source, and the task did not explicitly permit testing a disposable copy.
- By reasoning from the issue's data, that mutation would stay green in roughly 99.6% of runs of the existing suite, which is the gap finding 1 names.

### Dead code

None introduced. `resetTransport` has no remaining references in code. The strings mentioning `resetTransport` in `test/end2end_test.go` and `test/goaway_test.go` are log-noise declarations that predate this change.

### Verdict

- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed

Approve. The change is small, focused, and definitely improves code health. Finding 1 (a deterministic regression test) is the suggestion most worth taking up, in this PR or a follow-up.
