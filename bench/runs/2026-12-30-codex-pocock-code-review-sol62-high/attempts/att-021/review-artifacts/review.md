## Standards

**Documented standard · clientconn.go:922** — CONTRIBUTING.md requires meaningful commit messages. Commit `6214c9dd` names `resetBackoff()`, but the change transfers responsibility for releasing `ac.mu` to `resetTransportAndUnlock()`. The subject points reviewers to the wrong operation. Reword the subject to `Hold ac.mu through the call to resetTransportAndUnlock`.

**Judgment call · clientconn.go:1231** — The comment says `// resetTransportAndUnlock unconditionally connects the addrConn.` The helper returns immediately if `acCtx.Err() != nil`, and dialing can fail. Describe the attempt more precisely with `// resetTransportAndUnlock starts a connection attempt unless ac.ctx is already canceled.`

## Spec

No findings. Both `connect` and `updateAddrs` keep `ac.mu` locked until the helper sets `Connecting` or exits on cancellation. A second `connect` can no longer observe `Idle` between validation and that transition.

**Standards** 2 findings, most significant is the misleading commit subject. **Spec** 0 findings.
