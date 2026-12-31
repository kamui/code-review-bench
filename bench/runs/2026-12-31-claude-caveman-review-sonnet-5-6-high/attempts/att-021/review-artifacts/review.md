L990-996: 🟡 risk: pre-existing: empty `addrs` sets `Idle`, then `go ac.resetTransportAndUnlock()` flips to `Connecting`; `tryAllAddrs` loops zero times and returns nil, so `ac` stays `Connecting` (and `connect()` ignores it) until another `updateAddrs` or shutdown. In the `len(addrs) == 0` block, unlock and `return` after setting `Idle`.

L918-922: 🟡 risk: race fix has no regression test; the repro in #7365 is a flake seen in ~0.4% of runs. Add a test where a custom balancer calls `sc.Connect()` twice back-to-back and assert the server accepts exactly one connection.

L983-986: 🔵 nit: deferred `GracefulClose()` can now run while the spawned goroutine still owns `ac.mu`, so `onClose` blocks until that goroutine unlocks. No deadlock today; say so in this comment, and that nothing before the `Unlock` in `resetTransportAndUnlock` may wait on the old transport.

L1231: 🔵 nit: "unconditionally connects" is wrong: it returns without connecting when `ac.ctx` is canceled. Say "connects the addrConn unless `ac.ctx` is canceled".
