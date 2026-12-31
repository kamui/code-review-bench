## Standards

**Commit message — `clientconn.go:922`.** `CONTRIBUTING.md` asks for meaningful commit messages. Commit `6214c9dd` names `resetBackoff()`, which is a channel. The change moves responsibility for locking `ac.mu` to the callers of `resetTransport()`. Reword the subject to “Hold ac.mu when calling resetTransportAndUnlock”.

**Comment accuracy — `clientconn.go:1231`.** The comment says `resetTransportAndUnlock` “unconditionally connects the addrConn.” The helper returns immediately if the context is canceled, and a connection attempt can fail. Describe the behavior as “resetTransportAndUnlock attempts to connect the addrConn unless its context is canceled.”

No baseline code smells found.

## Spec

No findings. Both `connect` and `updateAddrs` keep `ac.mu` locked until `resetTransportAndUnlock` sets the state to `Connecting` or exits on cancellation. A second `connect` can no longer observe `Idle` between validation and the state change that starts the connection attempt.

I verified the lock paths by inspection. The focused `AuthorityRevive` test did not start because the Go launcher could not select a local toolchain.

**Summary** — Standards had 2 minor findings, chiefly the misleading commit subject. Spec had 0 findings.
