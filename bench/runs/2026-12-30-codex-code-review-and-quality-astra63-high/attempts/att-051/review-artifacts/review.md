## Review: grpc/grpc-go#7390 — Hold the mutex through transport reset

### Context

Reviewed `main...review-head` from `daab56344e612097fd50c46c433de5d9b6013837` to `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6`. I verified that `HEAD` matched `review-head` and `git status --short` was empty before and after testing.

In the base, two callers could both observe `Idle` and create transports in parallel. Only one remained tracked for cleanup. This change closes that gap.

### Findings

**Optional:** `clientconn.go:914–922` — Add a focused regression test for concurrent connection attempts. `Test/AuthorityRevive` checks for an extra transport, but its sequential watches leave the competing `Connect` calls to scheduler timing. The PR adds no direct test of that race. Start several `ac.connect()` calls together on one idle `addrConn` with a single address. Block the first dial in a counting dialer and verify that all other callers return without starting another dial before releasing it.

### Five-axis review

- **Correctness.** Both callers pass a locked `ac.mu` to `resetTransportAndUnlock`. A canceled context releases it immediately. Otherwise the helper sets `Connecting` before unlocking, so a competing caller cannot pass the same idle check. The deferred `GracefulClose` in `updateAddrs` can wait for that unlock, but the helper can release the mutex independently of the close callback.
- **Readability.** The helper name and comment make the caller’s locking obligation and the helper’s unlock explicit.
- **Architecture.** The change keeps the transition inside `addrConn` and follows the existing `AndUnlock` convention. It introduces no new state or dependencies.
- **Security.** The patch changes synchronization only. Address handling, credentials and trust boundaries are unchanged.
- **Performance.** The address-update path holds the mutex until the new goroutine runs its setup. Dialing and backoff waits remain outside the critical section.

### Verification

- All three focused packages built. `BackoffCancel`, `DialContextFailFast`, `ResetConnectBackoff`, `NetPipeConn` and `StateTransitions_SingleAddress` each passed 10 runs under `-race`. `git diff --check` passed.
- The sandbox denied loopback TCP listeners, so `AuthorityRevive`, the same-address no-op test and both pick-first address-attribute tests failed during setup. The author reported 399 failures in 100,000 attempts before the fix and none in 100,000 afterward. I could not independently reproduce that comparison.
- The full suite was outside the execution allowance. I skipped condition inversion because the diff adds no condition and the task did not authorize testing a modified copy.

### Verdict

**Approve** — Ready to merge. The patch fixes the pre-existing race, and I found no introduced regression.
