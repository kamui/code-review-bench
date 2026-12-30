## Review: fix(redis2): remove orphaned directory index members on listing

**Request changes**

Verified a clean `review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1` before verification and after review. The local merge-base is `db5a086d048c5c2d6e51e82bb070d20df04d688d`. The committed range adds 17 implementation lines and 143 test lines.

### Correctness

**Critical:** Replica lag can permanently hide a live entry. `weed/filer/redis2/universal_redis_store.go:245` — With `useReadOnly` or `routeByLatency` enabled, the directory slot can already show a new member while a replica for the value slot still misses both `GET` and `EXISTS`. `ZREM` writes to the primary, and line 246 skips restoration. Once replication catches up, direct lookup succeeds but listings have lost the name. Use primary reads for cleanup decisions or skip pruning when reads can go to replicas. Test a stale miss with a live primary value.

**Critical:** A failed restore can undo a successful insert. `weed/filer/redis2/universal_redis_store.go:238` — If `InsertEntry` completes between the listing miss and `ZREM`, its `ZAddNX` succeeds as a no-op against the old member. The helper removes that member and silently discards a failed `ZAddNX` at line 250. Later listings cannot retry because they only visit indexed names. Use an atomic check-and-remove for standalone Redis and colocated keys. For cross-slot keys, defer removal until a repair can survive an interrupted listing. Test a completed recreation followed by a failed restore.

Keep updates discoverable after Redis expiry. `weed/filer/redis2/universal_redis_store.go:208` — A writer can read an existing entry before its TTL elapses, then a listing can prune the expired member before the writer saves an update with a renewed TTL. `UpdateEntry` at lines 92–95 only runs `SET`, so it succeeds with a live value missing from the index. The base retained the member in this sequence. Have `UpdateEntry` reuse the index maintenance in `InsertEntry`, including the super-large-directory guard. Test expiry, listing, then updating the previously read entry and listing it again.

**Consider:** Exercise recreation through `ListDirectoryEntries`. `weed/filer/redis2/universal_redis_store_test.go:112` — The recreation test calls the helper directly with a live key. Replacing the helper call in the listing loop with plain `ZREM` would still satisfy all three tests. Use a Redis client hook to recreate the entry after the listing’s `GET` misses and verify that the next listing returns it.

### Readability and architecture

The helper keeps repair logic local to redis2 and explains the insert ordering. It reuses the prefixed directory key. The cluster store shares this helper across different read-routing modes, so the cleanup decision needs to account for how the client reads values.

### Security

Redis commands take keys and members as separate arguments. The change adds no credentials, dependencies or authorization paths.

### Performance

Each missing value adds two sequential Redis calls when removal succeeds, plus a third if restoration runs. Successful cleanup saves a lookup and log entry on subsequent listings. The existing range limit applies before filtering, so orphans can still consume the current page.

### Verification

The author reports a before/after run against Redis 8.x for deletion and TTL expiry. The head also adds a recreation test. Local `go test ./weed/filer/redis2` stopped before compilation because mise could not install Go 1.25.8 offline. A live Redis server was unavailable and the integration tests require `RUN_REDIS_TESTS=1`. The execution policy did not explicitly permit testing a disposable copy, so I skipped condition inversion.
