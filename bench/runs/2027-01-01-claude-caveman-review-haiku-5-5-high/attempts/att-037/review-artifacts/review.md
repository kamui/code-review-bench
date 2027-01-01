L986-996: 🟡 risk: `updateAddrs` returns still holding `ac.mu`; unlock delegated to goroutine (L996). Deferred `GracefulClose` (L986) runs in caller, its `onClose` (L1351) locks `ac.mu`, so caller blocks until goroutine unlocks. No deadlock seen, but fragile; stale comment L983-984. Fix: `tr := ac.transport`, nil it, drop `defer`, then `go tr.GracefulClose()`.

L1231: 🔵 nit: doc says "unconditionally connects" but function early-returns when `ac.ctx` is canceled. Fix: "connects unless `ac.ctx` already canceled".
