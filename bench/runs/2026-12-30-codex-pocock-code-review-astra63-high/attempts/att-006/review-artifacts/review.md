## Standards

**Judgment call — `clientconn.go:996`** `go ac.resetTransportAndUnlock()` keeps `ac.mu` locked until the new goroutine runs. During that wait, `getReadyTransport` and the `onClose` callback from the deferred `GracefulClose` can block. The handoff is valid, but `clientconn.go:1181–1184` asks callers to minimize time holding this RPC-path mutex. Consider capturing the attempt’s context and addresses and setting `Connecting` under the lock, then unlocking before launching the dial goroutine.

**Commit message — `6214c9dd` (`clientconn.go:922, 996, 1234`)** `CONTRIBUTING.md:57–61` calls for meaningful commit messages. “Make callers of resetBackoff() lock the mutex” names the wrong function, making the transport change harder to find in history. If curating the history, reword the subject to “Hold ac.mu when calling resetTransport”.

No hard code-standard violations or baseline smells found.

## Spec

No findings. Both `connect` and `updateAddrs` retain `ac.mu` through the handoff (`clientconn.go:922, 996`). The helper unlocks on cancellation or after setting `Connecting` (`clientconn.go:1235–1239, 1261–1262`). This closes the window in issue #7365 where two callers could both observe `Idle` and start duplicate connection attempts.

`Test/BackoffCancel` and `Test/ResetConnectBackoff` passed. The sandbox denied local TCP listeners, so `Test/AuthorityRevive`, `Test/UpdateAddresses_NoopIfCalledWithSameAddresses`, and `Test/StateTransitions_ReadyToConnecting` failed during setup before exercising the change.

**Summary** — Standards 2 findings, most significant is possible RPC delay during the mutex handoff. Spec 0 findings.
