# Thermo nuclear review: grpc/grpc-go#7390

Range: `daab5634..76ef33f4` (`clientconn.go`, +6 / -7)

No actionable findings.

## What the change does

`addrConn.connect()` and `addrConn.updateAddrs()` used to release `ac.mu` before calling `resetTransport()`, which took it again. A second caller could enter that gap, still see `Idle`, and start a parallel connection attempt. The function is now `resetTransportAndUnlock()`: callers pass in a held mutex, and it releases the mutex after moving to `Connecting`, or on the cancelled-context early return.

## What was traced

- **Lock release.** Both exits from the initial critical section unlock exactly once (`clientconn.go:1237` and `:1262`). Every early return in the two callers still unlocks for itself. The later lock/unlock pairs in the function are unchanged. There are no other callers.
- **Handing the lock to a goroutine.** `updateAddrs()` holds `ac.mu` when it runs `go ac.resetTransportAndUnlock()` (`clientconn.go:996`). Go mutexes are not tied to a goroutine, so this is legal.
- **Deferred `GracefulClose()`.** It runs as `updateAddrs()` returns, takes the transport's `t.mu`, and calls `onClose`, which waits for `ac.mu`. This cannot deadlock: the new goroutine never needs `t.mu` before it releases `ac.mu`. `onClose` then sees the old context cancelled and returns without touching the new attempt.
- **Work done under the lock.** Backoff calculation, the connect timeout, channelz logging and `updateConnectivityState()` were already done under `ac.mu`. The balancer notification is only queued on a serializer, so no balancer code runs with the lock held.
- **Shutdown.** `tearDown()` can no longer run between the state check and `Connecting`, so `Shutdown` cannot be overwritten. If the channel context is already cancelled, the function unlocks and returns.
- **Side benefit.** On the base, `updateAddrs()` briefly exposed a `READY` subchannel with a nil transport. The change closes that window too.
- **Other audit areas.** No public API, build or developer workflow, feature gate or security boundary is affected.

## What was run

- `go vet .` was clean and the root package passed with `-race`.
- A scratch test made four concurrent `connect()` calls on each of 1500 subchannels. More than one dial occurred in 5 of 1500 iterations on the base and 0 of 1500 on the head.
- A scratch stress test mixed `connect()` and `updateAddrs()` for 10 seconds under `-race`. The head had no deadlock or race report, and every sampled subchannel reached `READY`. `READY` with a nil transport was observed 3397 times on the base and never on the head.
- `Test/AuthorityRevive` passed 300 of 300 runs on the head.
- Connection-related tests in `./test`, the `balancer` packages other than `rls`, `resolver`, and `internal/transport` passed.

### One test failure, not attributed to this change

`balancer/rls` `Test/ControlChannelConnectivityStateMonitoring` failed once on the head ("Timed out waiting for resetBackoffDone") while several suites were running in parallel. It did not recur in 162 further runs on the head, or in 162 on the base, 150 of each under CPU contention.

The failing log shows the control-channel monitor reporting `READY` after the reconnect without the "back to READY" message, so it treated that as the first `READY`. The monitor polls channel state (`balancer/rls/control_channel.go:158-184`) and can miss a short-lived initial `READY` if it is not scheduled in time. That code is unchanged, and this PR does not alter the order of states a normal connection reports. The failure was not reproduced on the base, so this attribution rests on the log and the code.

## Limits

The full grpc-go suite was not run. The PR adds no deterministic regression test; the existing coverage is the formerly flaky `Test/AuthorityRevive`.
