## Review: grpc: Hold mutex while calling resetTransport to prevent concurrent connection attempts (grpc/grpc-go#7390)

**Verdict: Approve.** The change fixes the race it describes, and I found no regression in it. Nothing below is required before merge.

**Reviewed ref:** `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6` (`review-head`), against merge-base `daab56344e612097fd50c46c433de5d9b6013837`. The checkout was clean and on this head before the test runs, and still was after the probe. The change is 1 file, +6 / −7.

### What the change does
`connect()` and `updateAddrs()` now keep `ac.mu` locked into `resetTransportAndUnlock()`, which sets CONNECTING before unlocking. This closes the gap in which a second caller could still see IDLE and start a parallel transport.

### Findings

**Optional:** `clientconn.go:905-923`: add a regression test for the double dial.

The diff adds no test. The issue's `Test/AuthorityRevive` hit the race in only about 0.4% of runs, so reintroducing the bug would usually pass CI. The missing case is something like `TestConcurrentConnectDialsOnce`:

- A test balancer creates one SubConn and calls `Connect()` 20 times.
- A context dialer counts calls and blocks until its context is cancelled.
- The test asserts exactly one dial, repeated for a couple of hundred iterations.

A scratch version of this, run with `-race`, saw a second dial in 9 of 200 iterations on the base and 0 of 200 on the head. It uses only the public API and took about 2 s.

**Consider:** `clientconn.go:983-996`: say that `ac.mu` is handed to the new goroutine.

`updateAddrs` now returns with `ac.mu` still locked, and `go ac.resetTransportAndUnlock()` releases it. The deferred `GracefulClose()` can therefore run while the mutex is held. It calls `onClose` synchronously, which blocks on `ac.mu` until the new goroutine unlocks.

This does not deadlock today, because that goroutine needs nothing from the caller or the transport before unlocking. The existing comment ("We have to defer here because GracefulClose => onClose, which requires locking ac.mu") now suggests that deferring is enough, and it no longer is. A later change that makes `resetTransportAndUnlock` wait on the old transport before unlocking could deadlock.

A comment at the `go` statement would cover it: "ac.mu stays locked; resetTransportAndUnlock releases it. The deferred GracefulClose blocks in onClose until then, so nothing before that unlock may depend on the old transport."

**Nit:** `clientconn.go:1231`: "unconditionally connects the addrConn" overstates it.

The function returns without connecting when `ac.ctx` is already cancelled. What it skips is the check of `ac.state`, so "starts a connection attempt without checking `ac.state`; does nothing if `ac.ctx` is cancelled" would be accurate.

**FYI (pre-existing, not a regression):** `clientconn.go:990-996`: an empty address update leaves the SubConn in CONNECTING.

When a connecting or ready SubConn gets `UpdateAddresses(nil)`, it is set to IDLE and a new attempt starts anyway. `tryAllAddrs` loops over nothing and returns `nil`, which is treated as success, so the state stays CONNECTING. The probe saw `CONNECTING -> IDLE -> CONNECTING`, with no further transition within 200 ms, on both base and head. Returning after the IDLE transition (with `ac.mu` unlocked) would fix it, in a separate change.

### Five axes
- **Correctness:**
  - Both callers, `connect()` and `updateAddrs()`, hold the lock on entry, and no return path leaves it held.
  - Unlocking a `sync.Mutex` from a different goroutine is legal in Go.
  - I found no lock-order inversion. `GracefulClose` takes the transport lock and then `ac.mu`, and the new goroutine takes no transport lock before unlocking.
  - The head also closes a related window in the base: after `updateAddrs` on a READY SubConn, the state could still read READY with a nil transport until the new goroutine ran.
- **Readability:** The `...AndUnlock` name and doc comment make the lock contract visible. See the two comment suggestions above.
- **Architecture:** The fix stays within `addrConn` and removes an unlock and relock instead of adding a flag or state. Nothing became dead code.
- **Security:** No new input handling, secrets or dependencies.
- **Performance:** `ac.mu` is now held from the caller's check until CONNECTING is set. In `updateAddrs` that includes the time to schedule the new goroutine. I expect this to be negligible but did not benchmark it.

### Verification
Run offline with go1.26.5:

| Check | Result |
| --- | --- |
| `go vet .` | no output |
| `go test -race -count=1 .` | pass |
| `go test -count=1 ./test` (without `-race`) | pass |
| `go test -race -count=1000 -run 'Test/AuthorityRevive$' ./xds/internal/xdsclient/tests` | pass |

I also ran a scratch probe module in the work directory with `-race`, against the head and against an exported copy of the base:

| Probe | Base | Head |
| --- | --- | --- |
| Iterations with more than one dial after repeated `Connect()` | 9/200 | 0/200 |
| 300 address swaps on a READY SubConn | completed | completed |
| State sequence after an empty address update | `CONNECTING -> IDLE -> CONNECTING` | same |

**Limitations:**
- I did not run the condition inversion experiment, because the task did not explicitly permit mutating a disposable copy. The diff also adds no condition to invert. The base-versus-head probe is a before/after comparison, not a mutation run.
- I did not run the full grpc-go suite.
- The author reports 100,000 clean runs of `Test/AuthorityRevive`; I ran 1,000.
