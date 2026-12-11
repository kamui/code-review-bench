# Thermo Nuclear Review — `grpc/grpc-go#7390`

No actionable findings.

## Scope Audited

- Range: `daab56344e612097fd50c46c433de5d9b6013837..76ef33f44a600c3ed1a385979fd1dfbcade3fbb6` (`main...review-head`)
- Changed file: `clientconn.go` (`addrConn.connect`, `addrConn.updateAddrs`, `addrConn.resetTransportAndUnlock`)

## Verification Summary

1. **Locking and race-condition fix in `addrConn.connect` (`clientconn.go:905-924`)**:
   - `ac.mu` is acquired at entry, released on both early-return paths (`Shutdown` and non-`Idle`), and kept held into `ac.resetTransportAndUnlock()`.
   - Because `ac.resetTransportAndUnlock()` checks `ac.ctx.Err()` and transitions `ac.state` to `connectivity.Connecting` before releasing `ac.mu` (lines 1236–1262), concurrent `ac.connect()` calls (such as `pick_first`'s `UpdateClientConnState` and `ExitIdle` racing via `go acbw.ac.connect()`) are serialized and only one enters `tryAllAddrs`.
   - When `ac.ctx.Err() != nil`, `resetTransportAndUnlock()` unlocks `ac.mu` and returns without transitioning to `Connecting`, preserving prior behavior.

2. **Cross-goroutine mutex handoff and deferred `GracefulClose` in `addrConn.updateAddrs` (`clientconn.go:940-997`)**:
   - All early-return paths still unlock `ac.mu`. On the reconnect path, ownership of `ac.mu` is transferred to `go ac.resetTransportAndUnlock()`, which is permitted by `sync.Mutex` and establishes a Go memory-model happens-before edge via the `go` statement.
   - This also closes two pre-existing races: consecutive `updateAddrs` calls can no longer observe the same newly created `ac.ctx` and dial concurrently, and `getTransport` can no longer observe `(state == Ready, transport == nil)` between clearing `ac.transport` and transitioning to `Connecting`.
   - `defer ac.transport.GracefulClose()` runs on return from `updateAddrs` after `go ac.resetTransportAndUnlock()` has been spawned. Inside `http2Client.GracefulClose()` (`internal/transport/http2_client.go:1045-1064`), `t.mu` is held across `t.onClose(GoAwayInvalid)` (`clientconn.go:1351-1377`), which blocks on `ac.mu.Lock()` until the spawned goroutine unlocks `ac.mu`. Tracing every call in `resetTransportAndUnlock()` prior to `ac.mu.Unlock()` (`ac.ctx.Err()`, `ac.dopts.bs.Backoff`, `ac.dopts.minConnectTimeout`, `time.Now()`, `ac.updateConnectivityState` -> `channelz.Infof` + `ac.acbw.updateState` -> `buffer.Unbounded.Put`) confirms none acquire `t.mu`, wait on the balancer `CallbackSerializer` goroutine, or depend on any lock held by `updateAddrs` callers or `GracefulClose()`. No lock-order inversion or deadlock exists.

3. **`resetTransportAndUnlock` contract (`clientconn.go:1231-1304`)**:
   - Unexported method with only two call sites (`connect` and `updateAddrs`), both guaranteed to hold `ac.mu`.
   - Every exit path from the initial critical section (`acCtx.Err() != nil` at line 1237 and normal path at line 1262) unlocks `ac.mu`.

4. **Tests and static analysis run (offline, read-only clone)**:
   - `go vet .` passed.
   - `go test -race -v -run "Test/ResetConnectBackoff|Test/BackoffCancel|Test/UpdateAddresses_NoopIfCalledWithSameAddresses|Test/SubConnEmpty" . ./test` passed.
   - `go test -race -count=5 -run "Test/AuthorityRevive" ./xds/internal/xdsclient/tests` passed.
