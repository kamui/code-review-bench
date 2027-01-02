Fix closes the check-then-act window in `connect()` (Idle check and `Connecting` transition now one critical section). Focused `-race` runs of root-package and `./test` subconn/pick_first tests pass. `clientconn.go`:

L996: 🟡 risk: `ac.mu` handed to a new goroutine, so `updateAddrs` returns locked and deferred `ac.transport.GracefulClose()` (L986) parks in `onClose` on `ac.mu` while holding the old transport's `t.mu`; RPC-path `getReadyTransport` also stalls until that goroutine is scheduled. Deadlock-free only while the pre-unlock half of `resetTransportAndUnlock` never blocks. Run that half (ctx check, `Connecting`, unlock) inline in `updateAddrs` and spawn only `tryAllAddrs`+backoff; at minimum fix the now-stale L983-984 comment.

L922: 🟡 risk: no regression test; only evidence is a 0.4% flake in an xDS test. Add test firing N concurrent `sc.Connect()` on an Idle subchannel with a counting dialer, assert one dial.

L1231: 🔵 nit: "unconditionally connects" wrong — returns without connecting when `ac.ctx` is canceled, and also runs backoff. Say "starts a connection attempt unless `ac.ctx` is canceled".

L990-996: ❓ q: with `len(addrs) == 0` state goes Idle then straight to `Connecting` in the same critical section, and `tryAllAddrs` on an empty list returns nil, so subchannel sits in `Connecting` with nothing dialed (pre-existing). Intended, or should empty list return after Idle?
