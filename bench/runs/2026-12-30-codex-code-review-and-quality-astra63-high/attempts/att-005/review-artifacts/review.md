## Review: grpc/grpc-go#7390 — Hold mutex while calling resetTransport to prevent concurrent connection attempts

### Context

Reviewed `main...review-head` at `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6`. The checkout was clean before and after testing. On `main`, two callers could both observe `Idle` and create transports, leaving one untracked. The patch closes that gap. I found no introduced regression.

### Findings

**Consider:** `clientconn.go:922` — Add a focused regression test for concurrent `Connect` calls. The existing `AuthorityRevive` test can catch an extra connection during a 10 ms window, but it doesn’t force concurrent calls. Checking state notifications alone would miss duplicate dials because `updateConnectivityState` suppresses repeated states at `clientconn.go:1201–1203`. Start several `Connect` calls together on one idle SubConn with one address. Use a counting dialer that blocks the first attempt and assert that only one dial starts before releasing it.

### Five-axis review

- **Correctness** — Both callers keep `ac.mu` held until the helper publishes `Connecting` or exits on cancellation. Both paths release the lock (`clientconn.go:1235–1262`).
- **Readability** — The helper name and comment make the caller’s locking obligation and the helper’s unlock explicit.
- **Architecture** — The change keeps synchronization inside `addrConn`. The goroutine started at `clientconn.go:996` can unlock independently of the deferred `GracefulClose` callback, avoiding a circular wait.
- **Security** — No changes to credentials, trust boundaries, logging or dependencies.
- **Performance** — The fix prevents redundant dials. Network I/O and backoff waits remain outside the critical section.

### Verification

- The focused packages built. Five tests covering single-address state transitions, cancellation, dial failure and backoff passed 10 times each under `-race`. Three additional balancer and idle-mode tests passed under `-race`.
- The sandbox denied loopback TCP listeners. All 200 local `Test/AuthorityRevive` attempts and eight other TCP-dependent tests failed during setup. I couldn’t independently confirm the author’s reported 100,000 successful runs.
- The full suite was unavailable. I skipped condition inversion because the patch adds no condition and the execution policy didn’t authorize testing a modified copy.

### Verdict

**Approve** — Ready to merge. The mutex now protects the idle check and state transition as one operation.
