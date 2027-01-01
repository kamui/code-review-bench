## Review: grpc: Hold mutex while calling resetTransport to prevent concurrent connection attempts (grpc/grpc-go#7390)

**Verdict: Approve.** The fix is correct and closes the race it describes. Nothing below blocks merge; the one gap worth acting on is that the PR adds no regression test.

**Reviewed ref:** `review-head` at `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6`, range `main...review-head` (merge-base `daab56344e612097fd50c46c433de5d9b6013837`). `git status --short` was empty and `HEAD` matched the PR head before and after every command.

### Context

- [x] I understand what this change does and why

`addrConn.connect()` checked `ac.state == Idle` under `ac.mu`, released the lock, and `resetTransport()` then re-acquired it before moving to `Connecting`. Two `connect()` calls (each started by `go acbw.ac.connect()` in `balancer_wrapper.go:276`) could both see `Idle` in that gap and start two dial loops; only the transport stored in `ac.transport` was ever closed (issue #7365). The PR renames `resetTransport` to `resetTransportAndUnlock` and has both callers (`connect`, `updateAddrs`) enter it with `ac.mu` held, so the check and the transition to `Connecting` are one critical section.

Size: 1 file, +6 / −7. `clientconn.go` is 1838 lines, but the change shrinks it by one line.

### Findings

Ordered by leverage. All four are non-blocking.

1. **Consider:** `clientconn.go:922` — the PR fixes a race but adds no regression test. *(gap introduced by this change, not pre-existing)*

   The only thing guarding this invariant is `Test/AuthorityRevive` in `xds/internal/xdsclient/tests`, which failed about 0.4% of the time on the base (399 of 100000, per the issue). A revert or a future re-split of the critical section would show up as a rare flake in an unrelated package.

   A direct test is cheap. I ran one from a scratch module outside the clone: a custom balancer calls `sc.Connect()` 64 times on one IDLE subchannel, a `WithContextDialer` counts dials and blocks until its context is cancelled, and the test asserts exactly one dial. At head it passes 400 iterations under `-race` in 9.5s. I could not run it against the base (see Verification), so its failure rate before the fix is unknown. Suggested fix: add a test of that shape to `clientconn_test.go`, and confirm it fails on the base before merging.

2. **Consider:** `clientconn.go:983-996` — `go ac.resetTransportAndUnlock()` hands a locked `ac.mu` to a new goroutine, so `updateAddrs` now returns with the mutex still held. *(structural regression introduced by this change; not a correctness bug)*

   - The deferred `ac.transport.GracefulClose()` (lines 985-988) is documented as deferred because `GracefulClose => onClose` needs `ac.mu`. It used to run after the explicit unlock. It now runs while `ac.mu` is still held: it takes the old transport's `t.mu`, then blocks in `onClose` on `ac.mu` until the spawned goroutine reaches line 1262. The comment at 983-984 no longer describes why this works.
   - I checked this for deadlock and found none. The spawned goroutine's locked section (lines 1235-1262) only reads `ac` fields, computes the backoff and calls `updateConnectivityState`, which does a non-blocking `serializer.Schedule`. It never takes `t.mu` or anything the `UpdateAddresses` caller holds.
   - The cost is that `ac.mu` (flagged at line 1181 as an RPC-path mutex to be held minimally) is now held across a goroutine start. In practice this is negligible: when a transport exists the caller blocks at once and the new goroutine runs next.

   Suggested fix: keep lock and unlock in one function by splitting the method. A locked prelude captures `acCtx`, `addrs`, `backoffFor` and `connectDeadline` and sets `Connecting`; an unlocked body runs `tryAllAddrs` and the backoff. `connect()` would call prelude, unlock, body; `updateAddrs` would call prelude, unlock, `go body(...)`. That keeps the atomicity this PR adds and lets the deferred `GracefulClose` run after the unlock again. The author judged a restructuring risky in the review thread and a maintainer approved this shape, so this is their call. If the current shape stays, update the comment at 983-984 to say the deferred close waits for the spawned goroutine to release `ac.mu`.

3. **Nit:** `clientconn.go:1231-1233` — "unconditionally connects the addrConn" is not quite accurate: the function returns without connecting when `ac.ctx` is already cancelled (line 1236). Suggested wording: "resetTransportAndUnlock starts a connection attempt without checking ac.state; it is a no-op if ac.ctx is done. ac.mu must be held by the caller; it is released before this function blocks and is not held on return."

4. **FYI** *(pre-existing in the base, not introduced here)*: `clientconn.go:990-992` — when `updateAddrs` is called with an empty list on a CONNECTING or READY subchannel, it sets `Idle` and then starts a connection attempt anyway. `tryAllAddrs` returns `nil` for zero addresses (`firstConnErr` is never set), so the attempt is treated as a success and the subchannel stays in `Connecting` with no transport. The base behaves the same; this PR only removes the brief `Idle` window. No action needed in this PR. I did not check whether any in-tree balancer can pass an empty list (`pickfirst` rejects empty address lists earlier).

### Correctness

- [x] Change matches spec/task requirements
- [x] Edge cases handled
- [x] Error paths handled
- [ ] Tests cover the change adequately — see finding 1

Every path through `resetTransportAndUnlock` releases `ac.mu` exactly once before blocking work: the early return at 1236-1239, and line 1262 before `tryAllAddrs`. All later lock use is balanced. Both callers hold the lock on entry, and the early returns in `connect` and `updateAddrs` still unlock themselves. `tearDown`, `getReadyTransport` and a second `connect()` now simply wait and then see `Connecting`. The change also closes a second window in `updateAddrs`, where the state could be `Ready` with `ac.transport == nil` between the unlock and the goroutine's lock.

### Readability

- [x] Names are clear and consistent
- [x] Logic is straightforward
- [ ] No unnecessary complexity — see finding 2 (cross-goroutine lock handoff)

`...AndUnlock` states the contract clearly, and the doc comment requested in review is present (finding 3 is a wording nit).

### Architecture

- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size (already large; net −1 line)

Dead code: none. `resetTransport` has no remaining code references.

### Security

- [x] No secrets in code
- [x] Input validated at boundaries (not applicable)
- [x] No injection vulnerabilities (not applicable)
- [x] Auth checks in place (not applicable)
- [x] External data sources treated as untrusted (not applicable)

No security-relevant surface changed. The fix removes a path that could leave an orphaned transport open.

### Performance

- [x] No N+1 patterns (not applicable)
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

`connect()` now takes `ac.mu` once instead of twice. The only added hold time is the goroutine handoff in finding 2.

### Verification

- [x] Tests pass (focused packages only)
- [x] Build succeeds
- [x] Manual verification done

Author's story: `Test/AuthorityRevive` no longer flakes in 100000 runs, against 0.4% before. No new test.

What I ran at `76ef33f4`, offline, from the clone root:

| Command | Result |
| --- | --- |
| `go build .` and `go vet .` | clean |
| `go test -race -count=1 .` | ok, 13.8s |
| `go test -race -count=1 -run 'Test/(PickFirst\|.*UpdateAddresses.*\|.*SubConn.*)' ./test` | ok, 6.4s |
| `go test -count=200 -run 'Test/AuthorityRevive' ./xds/internal/xdsclient/tests` | ok, 24.7s |
| `go test -count=1500 -run 'Test/AuthorityRevive' ./xds/internal/xdsclient/tests` | ok, 186s |
| scratch-module probe (finding 1), `-race`, 400 × 64 concurrent `Connect()` | ok, 9.5s, one dial every time |

A first `-count=3000` run of `Test/AuthorityRevive` hit the five-minute limit with no result and is not counted. At the reported 0.4% base rate, 1700 clean runs would be very unlikely without the fix, assuming the race reproduces locally at a similar rate; I did not measure the base rate here.

Limitations:
- **Condition-inversion experiment not performed.** The clone is read-only and the task does not explicitly permit testing a disposable copy. The change also adds no condition to invert; it removes an unlock/lock pair. So I have no experimental evidence that any existing test fails when the fix is reverted, which is the gap finding 1 describes.
- The full grpc-go suite was not run; only the focused packages above.

### Verdict

- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed

No Critical or Required findings. Findings 1 and 2 are worth the author's consideration; 3 is optional; 4 is informational and pre-existing.
