`clientconn.go` — lock handoff closes the `connect()` check-then-act window; every path in `resetTransportAndUnlock` releases `ac.mu` exactly once. Focused root-package tests pass under `-race`.

L996: 🟡 risk: `go ac.resetTransportAndUnlock()` leaves `ac.mu` locked when `updateAddrs` returns, so the deferred `ac.transport.GracefulClose()` (L986) now runs `onClose` → `ac.mu.Lock()` while holding the old transport's `t.mu`, blocked until the new goroutine is scheduled and reaches its `Unlock`. No deadlock today (pre-unlock path never takes `t.mu`), but the L983-984 comment's premise ("defer because `onClose` needs `ac.mu`") no longer holds. Run the locked prelude (ctx check, deadline, `Connecting`, `Unlock`) inline in `updateAddrs` and spawn only `tryAllAddrs` + backoff; at minimum fix the comment.

L905-923: 🟡 risk: no deterministic regression test; fix rests on `TestAuthorityRevive` no longer flaking (0.4% before). Add a test firing N concurrent `SubConn.Connect()` on an IDLE subchannel with a counting dialer, assert one dial.

L1231: 🔵 nit: "unconditionally connects" is wrong — returns without connecting when `ac.ctx` is cancelled (L1236), and blocks through `tryAllAddrs` + backoff after releasing `ac.mu`. Reword: "starts a connection attempt unless ac.ctx is cancelled; releases ac.mu before dialing".
