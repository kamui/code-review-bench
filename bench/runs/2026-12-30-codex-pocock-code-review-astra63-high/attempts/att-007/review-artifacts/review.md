## Standards

**Misleading commit subject in `6214c9dd`** (`clientconn.go:922`, `clientconn.go:996`). [CONTRIBUTING.md:57–61](CONTRIBUTING.md#L57-L61) calls for meaningful commit messages. The subject says “Make callers of resetBackoff() lock the mutex,” but `resetBackoff` is a channel. The commit changes how callers of `resetTransport` hold `ac.mu`. If retaining this commit, reword the subject to “Hold ac.mu from connection validation through the Connecting transition.”

No lock or state contract violations or baseline code smells found in the three changed hunks.

## Spec

No findings. Both `connect` and `updateAddrs` pass the locked mutex to `resetTransportAndUnlock`. The helper sets `Connecting` before unlocking and dialing (`clientconn.go:1261–1264`). This closes the gap in issue #7365 where two callers could both observe `Idle`. The cancellation path also releases the mutex (`clientconn.go:1235–1239`).

`BackoffCancel` and `ResetConnectBackoff` passed. The sandbox denied local TCP listeners, so `AuthorityRevive` and `UpdateAddresses_NoopIfCalledWithSameAddresses` failed during setup before exercising the change.

**Summary** — Standards: 1 finding (misleading commit subject). Spec: 0 findings.
