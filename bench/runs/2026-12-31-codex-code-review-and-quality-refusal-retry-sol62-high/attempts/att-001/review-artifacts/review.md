## Review: grpc-go #7390 — Hold mutex while calling resetTransport to prevent concurrent connection attempts

**Verdict: Approve** — Ready to merge. No findings.

### Context

Reviewed `main...review-head` at `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6`. The checkout was clean before and after review, with the same HEAD and tree.

### Correctness

The duplicate transport race in #7365 predates this PR. Previously, two calls to `connect` could both observe `Idle` before either set `Connecting`. Now the first caller holds `ac.mu` through that transition. When `updateAddrs` restarts a connection, it passes the held mutex to the reset goroutine, so the goroutine captures the replacement context and addresses before another update can intervene. The helper unlocks on cancellation and before dialing. Both callers satisfy its locking contract.

### Readability

`resetTransportAndUnlock` and its comment make the caller’s responsibility explicit, especially at the asynchronous call site. The old helper has no remaining callers.

### Architecture

The change keeps the state transition in one private helper and uses the existing mutex. It adds no dependencies and shrinks `clientconn.go` by one line.

### Security

The change affects synchronization only. It introduces no new external inputs or changes to credentials, authentication, or logging.

### Performance

An address update can keep other callers waiting until the reset goroutine runs. Dialing and backoff occur outside the critical section. Preventing duplicate attempts avoids redundant connections that could outlive the subchannel’s reference to them.

### Verification

The existing xDS `Test/AuthorityRevive` checks for an unexpected second transport. The author reported 399 failures in 100,000 attempts before the fix and none in 100,000 afterward. The PR adds no test.

The default Go launcher attempted an online version lookup that failed. With the installed toolchain in offline mode, the focused xDS test binary built, but the sandbox denied the loopback listener at setup. The transport assertion therefore went unverified locally. `git diff --check` passed. The execution policy excluded the full suite and did not authorize testing a disposable copy for condition inversion. The diff also adds no conditional to invert.
