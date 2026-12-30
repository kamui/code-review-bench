## Review: grpc/grpc-go#7390 — Hold mutex while resetting transport

### Reviewed ref

Reviewed clean ref `review-head` at `76ef33f44a600c3ed1a385979fd1dfbcade3fbb6` (tree `ca9417ec8ca05f79c8bd3511936a4876e4881f83`). The checkout was clean before verification and remained clean afterward.

### Context

The change makes the idle-state check and transition to `Connecting` one mutex-protected operation. `updateAddrs` uses the same lock handoff when restarting a connection attempt. This closes the window where concurrent callers could both observe `Idle` and begin transport creation.

### Correctness

No concrete regression found. The helper releases `ac.mu` on both its canceled-context early return and the normal path before network dialing. In `updateAddrs`, the deferred `GracefulClose` callback can wait for the new goroutine to release the mutex, but the helper releases it without needing another lock acquisition, so this does not form a lock cycle.

The change has no dedicated regression test in the diff. The focused `Test/AuthorityRevive` command could not start: the environment's Go shim has no configured Go toolchain, and the offline environment cannot resolve one.

### Readability & simplicity

The helper name and doc comment make the lock contract and release behavior explicit. The change is small and keeps the control flow straightforward.

### Architecture

The caller-held lock makes the state validation and transition atomic, matching the intended synchronization boundary. The helper's contract is private and has only the two updated call sites.

### Security

No security-sensitive behavior or data flow changed.

### Performance

No material performance regression is apparent. The critical section now includes the existing setup work before the transition to `Connecting`; dialing still occurs after the mutex is released.

### Verification

- Inspected the full changed code and both call sites.
- Attempted the focused `Test/AuthorityRevive` test; it did not run because the Go shim could not resolve a configured toolchain offline.
- Did not perform the condition-inversion experiment because the task did not explicitly permit testing a disposable copy in the private work directory.
- Confirmed the reviewed ref and tree identity; the clone remained clean.

### Verdict

**Approve** — no concrete defects found in the committed change.

### Merge recommendation

Approve the change. The test result remains unverified in this environment.
