L986: 🟡 risk: deferred `GracefulClose` runs while `ac.mu` still held by handoff to `resetTransportAndUnlock` goroutine (L996). `onClose` locks `ac.mu` → blocks until goroutine unlocks. Works, but breaks invariant in L983 comment. Run close outside locked region or update comment and document handoff.

L1231: 🔵 nit: "unconditionally connects" contradicts early return when `ac.ctx` is done (L1236). Say "connects unless `ac.ctx` is done."
