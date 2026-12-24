# Thermo-nuclear review: grpc-go#7390 (`daab5634..76ef33f4`)

No actionable findings.

The change is confined to `clientconn.go`. `resetTransport` becomes `resetTransportAndUnlock`: it is entered with `ac.mu` held, and both callers (`connect` at `clientconn.go:922` and `updateAddrs` at `clientconn.go:996`) now hand it the lock instead of releasing it first. The check of the connectivity state and the move to `Connecting` are therefore one critical section. I found no bug, break or security problem introduced by this.

## What I traced

- **Unlock paths.** The function releases `ac.mu` on the cancelled-context return and before `tryAllAddrs`. The code before the second unlock has no other return. It has only two callers in the repository, and both hold the lock when they call it.
- **Lock handoff to a goroutine (`clientconn.go:996`).** Go allows a mutex to be unlocked by a goroutine other than the one that locked it. Under the lock the new goroutine runs the backoff calculation, the connect-timeout hook, and `updateConnectivityState`. The last of these logs, records channelz data and schedules a balancer callback on an unbounded, non-blocking queue. It takes neither `cc.mu` nor the old transport's lock.
- **Deferred `GracefulClose` in `updateAddrs`.** `updateAddrs` can now return while the new goroutine still holds `ac.mu`. `GracefulClose` calls `onClose` while holding the transport's `t.mu`, and `onClose` locks `ac.mu`. It can therefore wait briefly for that goroutine. The goroutine never waits on the old transport or on the caller of `updateAddrs`, so there is no lock cycle. `onClose` then sees the cancelled context and returns.
- **Other concurrent operations.** A second `updateAddrs` now blocks until the first attempt has captured its context, then cancels it. `tearDown` likewise waits, then sets `Shutdown` and cancels. `connect` sees a non-idle state and returns.
- **Readers of state and transport.** Before this change, `updateAddrs` on a `Ready` SubConn could unlock with `state == Ready` and `transport == nil` until the new goroutine ran. The lock is now held until the state is `Connecting`, except when the context is already cancelled.
- **Feature gates and developer experience.** The diff touches no flags, configuration, build steps or exported API.

## Tests run

All with `-race` against the head, offline, and all passed:

- `go test -count=1 .`
- `go test -count=1 ./test`
- `go test -count=1 ./balancer/grpclb/` (run together with `./balancer/pickfirst/...`)
- `go test -count=300 -run 'Test/AuthorityRevive' ./xds/internal/xdsclient/tests`

The `AuthorityRevive` result does not by itself show that the flake is fixed. The issue reports about a 0.4% failure rate, and I did not run the base for comparison. The conclusion that the `connect` race is closed comes from reading the code. The diff adds no deterministic regression test.
