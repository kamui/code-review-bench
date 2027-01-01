L985-986: 🟡 risk: deferred `GracefulClose()` now runs while `ac.mu` still held (ownership handed to `go ac.resetTransportAndUnlock()`, L996). `onClose` (L1352) blocks on lock until that goroutine unlocks. No deadlock seen (`Schedule` non-blocking, goroutine never waits on caller), but caller stalls and L983 comment is stale. Capture `tr := ac.transport`, set `ac.transport = nil`, then `go tr.GracefulClose()` after spawning reset goroutine.

L1231-1234: 🔵 nit: doc says "unconditionally connects", but func returns early when `acCtx.Err() != nil` (L1236). Say "connects unless `ac.ctx` is done".
