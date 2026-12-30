## Review: grpc-go #7390 — Hold mutex while calling resetTransport to prevent concurrent connection attempts

### Context

Verified a clean `review-head` at `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6` before testing. Reviewed `main...review-head` against merge-base `daab56344e612097fd50c46c433de5d9b6013837`. The duplicate transport reported in #7365 was a pre-existing race. Two callers could both observe `Idle` before either published `Connecting`, leaving one transport untracked.

### Findings

**Consider:** `clientconn.go:922` — Add a focused regression test that starts concurrent `Connect` calls on one idle SubConn. Use a blocking dialer to keep the first attempt pending and assert that only one dial starts. The existing `TestAuthorityRevive` catches a second transport only when scheduling exposes the race.

### Five-axis review

- **Correctness** — Both `connect` and `updateAddrs` now keep `ac.mu` locked through the handoff. The helper unlocks on cancellation or after publishing `Connecting`. A competing `connect` then sees a non-idle state and returns. The asynchronous restart can release the mutex even if the old transport’s deferred `GracefulClose` waits for it in `onClose`.
- **Readability** — The `AndUnlock` suffix and comment make the lock ownership transfer explicit at both call sites.
- **Architecture** — One private helper owns the state transition. The change removes the unlock/relock gap and adds no dependencies or unused code.
- **Security** — The change stays within local connection scheduling and leaves credential handling, address validation and authentication intact.
- **Performance** — Dialing and backoff still run outside the critical section. Address updates may briefly wait for the restart goroutine to run, while concurrent callers avoid duplicate dials.

### Verification

Both focused packages built with `-race`. `TestResetConnectBackoff` passed. The sandbox denied loopback listeners for `TestUpdateAddresses_NoopIfCalledWithSameAddresses` and `TestAuthorityRevive` before either reached its assertions. The issue reports 399 failures in 100,000 runs before the fix. The author reports zero in 100,000 afterward. I could not independently reproduce that comparison.

The diff adds no condition to invert, and the execution policy allows tests only from the read-only clone root. I skipped the mutation experiment. `git diff --check` passed and the checkout remained clean.

### Verdict

**Approve** — The patch closes the race at both entry points. I found no merge-blocking regression.
