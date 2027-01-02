## Review: grpc: Hold mutex while calling resetTransport to prevent concurrent connection attempts (grpc/grpc-go#7390)

**Verdict: Approve.** The change closes the race it targets, I found no correctness regression, and none of the comments below is required before merge.

Reviewed ref: `review-head` at `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6`, range `main...review-head` (merge-base `daab56344e612097fd50c46c433de5d9b6013837`). `git status --short` was empty and `HEAD` matched the PR head before and after every command.

### Context

- [x] I understand what this change does and why

`addrConn.connect()` used to check `ac.state == Idle` under `ac.mu`, unlock, and then call `resetTransport()`, which re-locked before moving the state to `Connecting`. A second `connect()` (or the `go ac.resetTransport()` from `updateAddrs`) could slip into that gap, still see `Idle`, and start a second dial loop. One transport ended up in `ac.transport` and the other was orphaned. The PR renames the function to `resetTransportAndUnlock()`, has both callers keep the lock, and lets the callee release it after the transition to `Connecting`. The diff is one file, +6/−7.

### Findings

Ordered by leverage. There are no Critical or Required findings.

1. **Consider:** `clientconn.go:983-996` — `updateAddrs` now returns with `ac.mu` still locked and relies on the goroutine started by `go ac.resetTransportAndUnlock()` to release it. That is safe today, but it leaves three things worth tightening (regression in clarity introduced by this change, not a functional bug):

- The comment at 983-984 ("We have to defer here because GracefulClose => onClose, which requires locking ac.mu") no longer describes what happens. The `defer` used to run after `ac.mu.Unlock()`; now the deferred `GracefulClose()` normally starts while `ac.mu` is still held. `http2Client.GracefulClose` (`internal/transport/http2_client.go:1045-1058`) takes `t.mu` and calls `onClose` synchronously, so the caller of `UpdateAddresses` parks on `ac.mu` inside `onClose`, holding the old transport's `t.mu`, until the new goroutine is scheduled and reaches its unlock at 1237 or 1262. I checked that this cannot deadlock: before unlocking, the new goroutine only reads `ac` fields, calls `bs.Backoff`/`minConnectTimeout`, and calls `updateConnectivityState`, which only enqueues on the balancer serializer (`balancer_wrapper.go:255-265`). It needs nothing the parked caller holds.
- `ac.mu` is documented at 1181-1184 as an RPC-path mutex whose usage "should be minimized". It is now held across a goroutine start, so `getReadyTransport()` callers in the picker (`picker_wrapper.go:183`) wait out a scheduling gap rather than a few field writes. This is normally microseconds; I did not measure it.
- The unlock obligation now crosses a goroutine boundary, which the `...AndUnlock` name documents for a direct call but not for a `go` statement.

Suggested fix (either one): keep the hand-off and rewrite the comment at 983-984 to say that `ac.mu` is released by the goroutine started below and that the deferred `GracefulClose` waits for it; or split the function so the locked prelude (ctx check, address snapshot, backoff/deadline computation, transition to `Connecting`) runs inline in `connect()` and `updateAddrs()`, each caller unlocks in its own goroutine, and only the dial/backoff loop is started with `go`. The second option removes the cross-goroutine unlock and keeps the fix's atomicity.

2. **Consider:** `clientconn.go:905-923` — the change ships without a regression test in the package it fixes. The only evidence is the author's 100000 runs of `Test/AuthorityRevive` in `xds/internal/xdsclient/tests`, an indirect test that failed about 0.4% of the time before the fix. Nothing in the root `grpc` package or `test/` asserts the invariant this PR establishes, so a later edit that reopens the gap between the `Idle` check and the transition to `Connecting` would surface only as a rare flake in an unrelated xDS test.

Missing test case: on an idle SubConn, call `SubConn.Connect()` from many goroutines at once (and, as a second case, call `UpdateAddresses` twice in quick succession while `Connecting`) with a counting dialer, and assert that exactly one connection attempt is live per address. Such a test is probabilistic against the base code, since there is no seam to force the interleaving, so it needs a loop or `-count` to be a useful guard. That is why this is a suggestion rather than a required change.

3. **Nit:** `clientconn.go:1231-1233` — the new doc comment says the function "unconditionally connects the addrConn", but it returns without connecting, and without changing state, when `ac.ctx` is already cancelled (1236-1238). Something like "starts a connection attempt unless ac.ctx is cancelled" would match the code. Line 1233 is also 85 columns, while the surrounding comments in this file wrap at 80.

4. **FYI** (pre-existing, not introduced by this change) `test/goaway_test.go:271` — the log-noise phrases "grpc: addrConn.resetTransport failed to create client transport" (also at 345, 434 and 473, and "Conn.resetTransport failed to create client transport" at `test/end2end_test.go:3597` and 3637) match no log line in non-test code at either the base or the head. They were already stale; the rename in this PR removes the last function they could have referred to. No action is needed for this PR.

### Correctness

- [x] Change matches spec/task requirements
- [x] Edge cases handled
- [x] Error paths handled
- [ ] Tests cover the change adequately — see finding 2

What I checked against callers and guards:

- **The race is closed.** In `connect()` (905-923) the `Idle` check and the transition to `Connecting` (1261) are now one critical section. The only caller is `go acbw.ac.connect()` at `balancer_wrapper.go:276`.
- **A second, unreported instance is closed too.** On the base, two quick `updateAddrs` calls could each spawn a `resetTransport` goroutine that read the same, newest `ac.ctx`, giving two live dial loops. At head, each spawned goroutine reads `ac.ctx` before the next `updateAddrs` can replace it, and the superseded loop exits on its cancelled context.
- **Lock balance.** Every return in `connect()` and `updateAddrs()` unlocks exactly once or hands off to `resetTransportAndUnlock()`, which unlocks exactly once on both of its paths (1237, 1262) before any blocking work.
- **No deadlock from the hand-off** in `updateAddrs`. Details are in finding 1.
- **`tearDown` and channel close.** `tearDown` now waits for the spawned goroutine's unlock, then sets `Shutdown` and cancels; the dial loop sees the cancelled context. The early return on a cancelled `ac.ctx` (1236-1238) behaves as it did on the base.
- **Side benefit.** When `updateAddrs` runs on a `Ready` addrConn connected to a removed address, the base briefly exposed `state == Ready` with `ac.transport == nil`. At head that intermediate state is no longer observable under `ac.mu`.

### Readability

- [x] Names are clear and consistent
- [ ] Logic is straightforward — see finding 1
- [x] No unnecessary complexity

The `...AndUnlock` name and the doc comment requested in review make the contract explicit for the direct call in `connect()`. The `go` call site in `updateAddrs` is the part that is harder to follow (findings 1 and 3).

### Architecture

- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size

`clientconn.go` is 1838 lines, already past the skill's ~1000-line inspection signal, but this change shrinks it by one line, so there is nothing to decompose on its account. No dependencies were added or changed.

### Security

- [x] No secrets in code
- [x] Input validated at boundaries (not applicable: no new inputs)
- [x] No injection vulnerabilities
- [x] Auth checks in place (not applicable)
- [x] External data sources treated as untrusted (not applicable)

The change touches internal lock scope only. Fewer orphaned transports is a small resource-hygiene improvement.

### Performance

- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

`connect()` saves one unlock/lock pair. `updateAddrs` now holds the RPC-path mutex across a goroutine start (finding 1), which I did not measure.

### Verification

- [x] Tests pass
- [x] Build succeeds
- [ ] Manual verification done (if applicable) — not applicable

Author's story: 100000 runs of `Test/AuthorityRevive` without a flake after the fix, against about 0.4% failures before it (399 of 100000). Codecov reported all modified lines covered. No new test was added.

What I ran, offline, from the clone root at `76ef33f4` with the allowed Go environment (Go 1.26.5):

| Command | Result |
| --- | --- |
| `go build .` | ok |
| `go vet .` | ok, no output |
| `go test -race -count=1 .` | ok, 14.1s |
| `go test -race -count=1 -run 'Test/(SubConnEmpty\|PickFirst\|Pickfirst\|GoAway\|HealthCheck\|StateTransitions)' ./test/` | ok, 13.2s |
| `go test -count=2000 -run 'Test/AuthorityRevive' ./xds/internal/xdsclient/tests/` | ok, 2000 of 2000 passed, 251.6s |

Limits on that evidence:

- **The condition-inversion experiment was not performed.** The task permits it only on a disposable copy in the private work directory, and the execution policy does not grant one: go commands run from the clone root and the clone may not be modified. The change also adds no condition to invert. The equivalent mutation is restoring the base's unlock/re-lock gap, and I could not run the base here. So "would the tests catch a regression" is answered by reading, not by experiment, and the answer is: only probabilistically, through `Test/AuthorityRevive`.
- The 2000 clean runs are consistent with the fix but are weak evidence on their own, because I have no base failure rate on this machine. At the author's reported 0.4%, a clean run of 2000 on the base would have a probability of about 0.03%.
- The full grpc-go suite was not run; it does not fit the allowance.

### Change description

The title is imperative and stands alone, the body explains the mechanism, links the issue analysis and carries a release note. Nothing to change.

### Dead code

None introduced. `resetTransport` has no remaining callers or definitions; the only leftover references are the pre-existing stale test strings in finding 4.

### Verdict

- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed
