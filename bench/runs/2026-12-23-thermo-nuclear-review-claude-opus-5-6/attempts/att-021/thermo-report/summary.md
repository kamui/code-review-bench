# Thermo-nuclear review: grpc/grpc-go#7390

Range: `daab56344e612097fd50c46c433de5d9b6013837..76ef33f44a600c3ed1a385979fd1dfbcade3fbb6` (`clientconn.go`, +6 / -7)

No actionable findings.

## What the change does

`addrConn.connect()` and `addrConn.updateAddrs()` used to release `ac.mu` and let `resetTransport()` take it again. A second caller could enter that gap, still see `IDLE` (or a stale `CONNECTING`/`READY`), and start a second connection attempt on the same context. The callers now keep the mutex, and `resetTransportAndUnlock()` releases it after moving the state to `CONNECTING`.

## What I traced

- **Every path releases the lock once.** `resetTransportAndUnlock` unlocks either on the cancelled-context return or right after setting `CONNECTING`. Every later lock in the function is paired. The early returns in `connect()` and `updateAddrs()` still unlock for themselves. No callers of the old name remain.
- **Handing the lock to a goroutine in `updateAddrs` is valid.** A Go `sync.Mutex` is not tied to a goroutine. The spawned goroutine does nothing that can block before it unlocks: it computes the backoff and timeout, and `updateConnectivityState` only queues a callback on the serializer.
- **The deferred `GracefulClose()` does not deadlock.** It can now run while the new goroutine still holds `ac.mu`, and it takes `t.mu` and then `ac.mu` through `onClose`. The goroutine never takes `t.mu` while holding `ac.mu`, so `onClose` only waits briefly. It then sees its cancelled context and returns without changing state.
- **Shutdown is still safe.** `tearDown` needs `ac.mu`, so it runs either before the state check, which then sees `SHUTDOWN`, or after `CONNECTING` is set, in which case it cancels the context the attempt captured. `SHUTDOWN` cannot be overwritten by `CONNECTING`.
- **No new work happens under the lock.** The backoff and minimum-connect-timeout functions were already called with `ac.mu` held.
- **API, developer workflow, feature gates and security.** Only an unexported method changed. I found no effect in any of these areas.

## What I ran

All runs were offline with `-race`. The probe was added through a Go build overlay, so the clone was not modified.

| Check | Result |
| --- | --- |
| Probe: 8 concurrent `connect()` calls on an idle `addrConn`, 300 iterations, base code | more than one dial in 36 of 300 |
| Same probe, head code | more than one dial in 0 of 300 |
| Probe: `updateAddrs`, `connect` and `Close` interleaved, 300 iterations, head code | no deadlock, always ended in `SHUTDOWN` |
| Root `grpc` package tests | pass |
| `xds/internal/xdsclient/tests`, authority tests, `-count=100` | pass |
| `test` package, subset selected by name (pick_first, GOAWAY, SubConn, backoff, idle, health check and similar) | pass |

The full grpc-go suite was not run. The PR adds no dedicated regression test; the existing `Test/AuthorityRevive` covers the race only probabilistically.

## Existing behaviour, not changed by this PR

When `updateAddrs` receives an empty address list while connecting or connected, it sets `IDLE` and then still starts a connection attempt. With no addresses to try, that attempt leaves the state at `CONNECTING`. The base code does the same, so this is out of scope and not a finding.
