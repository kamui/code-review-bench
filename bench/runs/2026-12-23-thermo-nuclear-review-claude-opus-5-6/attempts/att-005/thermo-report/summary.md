# Thermo-nuclear review: grpc/grpc-go#7390

Range: `daab5634..76ef33f4` (`clientconn.go`, +6 / -7)

No actionable findings.

## What the change does

`addrConn.connect()` and `addrConn.updateAddrs()` used to release `ac.mu` and let `resetTransport()` take it again. `resetTransportAndUnlock()` now inherits the held lock. The check that justifies a connection attempt and the move to CONNECTING therefore happen in one critical section.

## What I traced

- **Lock release.** `resetTransportAndUnlock` has one early return (`acCtx.Err() != nil`), which unlocks. The normal path unlocks right after the CONNECTING update and before `tryAllAddrs`. Later lock/unlock pairs are unchanged. All early returns in both callers still unlock, and there are no other callers.
- **Lock handoff to a goroutine in `updateAddrs`.** The function now returns with `ac.mu` held, and its deferred `ac.transport.GracefulClose()` calls `onClose`, which locks `ac.mu`. That call can wait for the new goroutine, but it cannot deadlock. While holding the lock, the goroutine only computes the backoff and connect timeout, updates channelz and logs, and queues a state update on the unbounded callback serializer. It never needs the transport's mutex, `cc.mu`, or progress from the serializer goroutine that may have called `UpdateAddresses`.
- **Late `onClose`.** `updateAddrs` cancels the old context before the handoff. The old transport's `onClose` therefore returns at its `ctx.Err()` check and cannot overwrite the new CONNECTING state or clear the new transport.
- **Teardown.** `tearDown` can no longer run between the caller's check and the CONNECTING update. If it runs afterwards, it cancels the captured context, and the existing checks in `tryAllAddrs` and `createTransport` handle that as before.
- **Overlapping address updates.** On the base, two updates could each start a goroutine that then read the same latest `ac.ctx`, giving two live attempts. On the head, the second update waits until the first attempt has captured its own context, then cancels it.
- **Security, developer workflow, feature gates.** No API, configuration, dependency, build or gating change.

## What I ran

- `go vet .` and `go test -race .`: passed.
- `go test -race ./test`, limited to the state transition, pick_first, GoAway, SubConn and balancer tests: passed.
- `Test/AuthorityRevive` with `-race -count=300`: passed.
- A scratch stress test with `-race`, run against base and head. Each iteration had 8 goroutines acting on one SubConn, then counted the server-side connections still open. More than one means an orphaned transport.

| Scenario (300 iterations each) | Base: iterations with orphans | Head: iterations with orphans |
| --- | --- | --- |
| Concurrent `Connect` | 12 (17 extra connections) | 0 |
| Concurrent `UpdateAddresses` and `Connect` | 260 (771 extra connections) | 0 |

There were no deadlocks or race reports on the head.

## Limits

The full grpc-go suite was not run because it is outside the execution allowance. The PR adds no dedicated regression test; the existing `Test/AuthorityRevive` exercises the `Connect` race only intermittently.
