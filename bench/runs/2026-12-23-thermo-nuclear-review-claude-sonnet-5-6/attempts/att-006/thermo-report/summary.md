# Thermo nuclear review: grpc-go#7390 (`daab5634..76ef33f4`)

No actionable findings.

## What the change does

`resetTransport` is now `resetTransportAndUnlock`, and both callers hand it a locked `ac.mu`. In `connect()` (`clientconn.go:914-922`), the `Idle` check and the move to `Connecting` now happen in one critical section. This closes the window in which two `Connect()` goroutines could both see `Idle` and each dial a transport.

## What I checked

- **Callers and unlock paths.** `connect()` and `updateAddrs()` are the only callers, and both hold `ac.mu` when they call. The function releases it on the cancelled-context return (`clientconn.go:1236-1239`) and on the normal path before dialing (`clientconn.go:1261-1262`).
- **Lock handoff in `updateAddrs` (`clientconn.go:994-996`).** The lock is now unlocked by a different goroutine from the one that locked it, which Go's `sync.Mutex` allows.
- **Deferred `GracefulClose` in `updateAddrs` (`clientconn.go:984-987`).** It can now run while the new goroutine still holds `ac.mu`. It takes the transport's `t.mu` and then calls `onClose`, which waits for `ac.mu`. I found no deadlock. Before releasing `ac.mu`, the new goroutine does not take the old transport's `t.mu` or `cc.mu`. Its state notification only queues a callback on the serializer and does not block. `onClose` then sees the old, cancelled context and returns.
- **State visible to other code.** The address snapshot and the `Connecting` transition are now atomic with the caller's state check. A concurrent `updateAddrs` therefore cannot slip in between them in `connect()`, and `connect()` cannot slip in while `updateAddrs` is restarting a connection. `tearDown` still cancels the context, and `createTransport` still checks it under the lock.
- **Security, feature gates and developer workflow.** The change touches no exported API, configuration, environment variable, credential handling or feature gate.

## Tests run (Go 1.26.5, offline)

All of these passed:

- `go vet .`
- `go test -race -count=1 .`
- `go test -race -count=1 ./test`, filtered to tests matching GoAway, SubConn, UpdateAddresses, PickFirst, Health, Idle, Connectivity, StateChange, Backoff or Reconnect
- `go test -race -count=1 ./balancer/grpclb ./internal/balancer/gracefulswitch` (`./balancer/pickfirst` has no test files)
- `go test -race -count=200 -run Test/AuthorityRevive ./xds/internal/xdsclient/tests`

The 200 repetitions are weak evidence on their own, given the roughly 0.4% failure rate reported in the originating issue. The conclusion that the race is closed rests mainly on reading the code. I did not run the full suite.
