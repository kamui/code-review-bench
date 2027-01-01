# Code review: grpc/grpc-go#7390 — "Hold mutex while calling resetTransport to prevent concurrent connection attempts"

**Reviewed ref:** `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6` (`review-head`, equal to the PR head). Range `main...review-head` (merge-base `daab56344e612097fd50c46c433de5d9b6013837`). One file changed: `clientconn.go`, +6 / −7. The checkout was clean (`git status --short` empty) before and after the review.

**Verdict:** Approve. No Critical or Required findings. Two optional items below.

## Context

`addrConn.connect()` (clientconn.go:906) checked that the state was Idle, released `ac.mu`, and then called `resetTransport()`, which re-acquired the lock and set Connecting. Two callers could both pass the Idle check in that gap and start two dials. The same gap existed in `updateAddrs`, which released the lock before `go ac.resetTransport()`. The change removes the gap: the lock is now held from the state check until `updateConnectivityState(Connecting)`, and `resetTransport` becomes `resetTransportAndUnlock`, which expects the caller to hold the lock and releases it on every path.

## Five-axis review

**1. Correctness — no defect found.**
- `connect()` (clientconn.go:918–922): Idle check and hand-off to `resetTransportAndUnlock` happen under one lock hold. The Shutdown and non-Idle early returns still unlock.
- `resetTransportAndUnlock` (clientconn.go:1234–1240): the `acCtx.Err()` early return unlocks. After `updateConnectivityState(Connecting)` (clientconn.go:1260) the lock is released before `tryAllAddrs`, as before. The backoff and success paths are unchanged.
- `updateAddrs` (clientconn.go:948–996): every early return still unlocks. The only non-trivial path is the final `go ac.resetTransportAndUnlock()`. The spawned goroutine takes over the lock and releases it after it has set the state. Traced behaviour below.
- No remaining non-test references to `resetTransport`. The only matches are log-string expectations in `test/` (see FYI).

**2. Readability — acceptable.** The `...AndUnlock` name and the doc comment at clientconn.go:1231–1233 state the lock contract. The naming is consistent with the `Locked` convention in the file. The cross-goroutine unlock (item 1 below) is the one thing that takes a second read.

**3. Architecture — one fragile spot.** The change is small and adds no conditionals. It does move lock ownership across a `go` statement in `updateAddrs`. Go permits unlocking a mutex from another goroutine, so this is correct, but the invariant now lives in a convention between two functions and the comment at clientconn.go:983–985 has not been updated to match (item 1).

**4. Security — not applicable.** No external input or trust boundary is touched.

**5. Performance — no regression.** The same work is done. In `updateAddrs`, the deferred `GracefulClose` now blocks briefly until the spawned goroutine releases the lock. That wait is bounded by the goroutine's first state transition.

### Deadlock check for item 1

I traced the deferred call at clientconn.go:986:
- `GracefulClose` (internal/transport/http2_client.go:1045) calls `t.onClose` synchronously.
- `onClose` is the closure at clientconn.go:1351, which calls `ac.mu.Lock()`.
- The lock is held by the spawned goroutine, which only takes the lock, sets Connecting, and releases it (or returns early). It never waits on the `updateAddrs` caller.
- `updateConnectivityState` → `acbw.updateState` (balancer_wrapper.go:256) schedules on the serializer and returns without waiting.

So `onClose` waits for the unlock and then runs. I found no deadlock.

## Findings

**Consider:** The deferred `ac.transport.GracefulClose()` at clientconn.go:986 now runs while `ac.mu` is still held by the goroutine started at clientconn.go:996. The comment at clientconn.go:983–985 ("We have to defer here because GracefulClose => onClose, which requires locking ac.mu") implies the lock is released before the deferred call, which is no longer true. Failure scenario: none found. The deferred call now waits on the spawned goroutine's unlock, which happens without waiting on this goroutine. Suggested change: update the comment to say the lock is handed to the spawned goroutine, or restructure so the lock is not transferred across the `go` statement.

**Optional:** The PR adds no regression test. Verification rests on the author's claim of 100000 Forge runs without the AuthorityRevive flake (PR body, issue comment 1). Nothing in the tree would fail if the lock were released early again. Suggested change: a deterministic test that calls `connect()` twice on an Idle addrConn, or calls `updateAddrs` while Idle, and counts `createTransport` calls. If that is hard to make deterministic, say so in the PR and rely on the existing flake test.

## Verification story

Run from the clone root with the offline Go environment (`GOPROXY=off`, `GOTOOLCHAIN=local`):

| Command | Result |
| --- | --- |
| `go vet .` | exit 0 |
| `go test -count=1 .` | ok (10.8s) |
| `go test -race -count=1 .` | ok (14.7s), no race reports |
| `go test -count=1 -run '^Test$/(Goaway|Reconnect|Backoff|Idle|Balancer|SubConn|Dial|Conn)' ./test/` | ok (3.4s). Focused subset only. |

The clone was unchanged after each run (`git status --short` empty, HEAD unchanged).

**Not performed or not verified:**
- The AuthorityRevive test in `xds/internal/xdsclient/tests` (the originating flake) was not run. I did not reproduce the 0.4% flake rate or the 100000-run claim.
- The full grpc-go suite, and network-dependent tests, were not run (outside the execution allowance).
- **Condition inversion experiment: not performed.** The task does not explicitly permit mutating a disposable copy in the private work directory. The change also adds no conditional to invert, so the skill's mutation step does not map directly. The question "would the tests catch a regression of this lock placement?" is therefore unanswered by experiment. This is the basis for the Optional regression-test item above.

## FYI

- **FYI (pre-existing, not affected by this change):** `test/goaway_test.go:271,345,434,473` and `test/end2end_test.go:3597,3637` expect log text containing `addrConn.resetTransport failed to create client transport`. Main logs `addrConn.createTransport failed to connect to %s` (clientconn.go:1391). The expectations were already stale before this change, and the change does not alter emitted log text. I did not verify whether those expectations are asserted in the tests I ran.

## Merge recommendation

**Approve.** The change closes the window the issue describes, and the lock contract is enforced by the code paths I traced. The root package passes with and without `-race`, and the focused `./test` subset passes. Neither optional item blocks merge. The PR is already merged per the packet, so this recommendation applies to the reviewed ref.
