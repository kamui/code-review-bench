# Thermo nuclear review: grpc/grpc-go#7390

Range: `daab56344e612097fd50c46c433de5d9b6013837..76ef33f44a600c3ed1a385979fd1dfbcade3fbb6` (`clientconn.go`, +6 −7)

No actionable findings.

The change closes the race it targets. `connect()` now checks for `Idle` and moves to `Connecting` under one hold of `ac.mu`. `updateAddrs()` hands its held lock to the new `resetTransportAndUnlock` goroutine, so no other `Connect` or `UpdateAddresses` call can get in before the state and context have been read and set.

## What I traced

- **Callers and unlock paths.** `resetTransportAndUnlock` has two callers, `connect` (`clientconn.go:922`) and `updateAddrs` (`clientconn.go:996`), and both reach it with `ac.mu` held. The function releases the lock on the cancelled-context return and before `tryAllAddrs`. Unlocking from a different goroutine than the one that locked is legal for `sync.Mutex`.
- **Deadlock through the deferred `GracefulClose` (`clientconn.go:986`).** This was the main risk. The deferred call now runs while `ac.mu` may still be held by the new goroutine. `GracefulClose` calls `onClose` while holding the transport's `t.mu` (`internal/transport/http2_client.go:1055`), and `onClose` locks `ac.mu`. It can therefore wait briefly, but it cannot deadlock. Before unlocking, the goroutine only computes the backoff and deadline, updates the state, logs, and schedules the listener callback without blocking. None of that needs `t.mu` or anything held by the `updateAddrs` caller.
- **Concurrent `tearDown` and `updateAddrs`.** Each now runs wholly before or after the state transition. An older connection attempt still sees its own context cancelled and leaves the new state alone.
- **State visible to other readers.** A `Ready` subchannel whose transport has just been cleared by `updateAddrs` is no longer observable through `ac.mu` before it becomes `Connecting`, outside of channel shutdown.
- **Other areas.** I found no change to any exported API, feature gating, developer workflow or security-relevant input handling.

## Note (not a finding)

The comment at `clientconn.go:983`, "We have to defer here because GracefulClose => onClose, which requires locking ac.mu", is now incomplete. Deferring no longer guarantees the lock is free when `GracefulClose` runs. It is safe only because the spawned goroutine releases the lock without depending on this one. No failure follows from this today.

## Verification

All runs were offline, and the clone stayed clean.

| Check | Result |
| --- | --- |
| `go vet .` | no output |
| `go test -race` on `.` and `./balancer/grpclb` | passed (`./balancer/pickfirst` has no test files) |
| `go test -race ./test/` | passed |
| `Test/AuthorityRevive`, 1000 runs without `-race` | passed |
| `Test/AuthorityRevive`, 2000 runs with `-race` | hit my time limit, so it gave no result |

I also wrote a scratch stress test outside the clone. It uses a custom balancer against two local servers, issues 20 `Connect` calls at once, then mixes `UpdateAddresses` and `Connect` from four goroutines. It ran for 300 iterations on each side, with `-race`:

| | Head | Base |
| --- | --- | --- |
| Iterations with an extra connection at startup | 0 | 13 |
| Iterations with more than one connection left open | 0 | 144 |
| Deadlocks, or failures to return to `Ready` | 0 | 0 |

The stress test sends no RPCs, so it exercises `GracefulClose` only on transports with no active streams.
