## Review: seaweedfs/seaweedfs#10735 — Remove orphaned Redis2 directory index members on listing

**Verdict — Request changes.** Both findings are regressions. Previously, a missing value caused the listing to skip the name and retain its index member.

### Correctness

**Critical:** `weed/filer/redis2/universal_redis_store.go:245–247` — **A lagging replica can permanently hide a live entry.** With `useReadOnly` or `routeByLatency` enabled in `redis_cluster_store.go:53–54`, the directory index can reflect an insert before the value replica catches up. Both `GET` and `EXISTS` can miss, so `ZREM` deletes the member on the primary and the helper skips restoration. Replication catching up cannot restore the name because listings start from the index. Require authoritative primary reads for cleanup decisions. Disable this repair when primary reads cannot be guaranteed. Test a visible index with two stale value reads and verify the live member survives.

**Critical:** `weed/filer/redis2/universal_redis_store.go:238–250` — **A failed repair can leave a successfully recreated entry unlisted.** After a listing misses, `InsertEntry` can finish with `ZAddNX` doing nothing because the old member still exists. If Redis executes `ZREM` but its reply is lost and retries fail, line 239 exits before checking the value. A failed `ZAddNX` at line 250 has the same effect. Later listings have no member to revisit, and `UpdateEntry` only writes the value. Avoid relying on a compensating write. Use an atomic check and removal for colocated keys. Across slots, `WATCH` the directory index on its primary, check the value on its primary, then issue `ZREM` through `EXEC` only on confirmed absence. Skip cleanup on conflicts or read failures. Add a fault-injection test for a lost removal reply after recreation.

### Readability, architecture, security and performance

The helper keeps repair logic local to Redis2 and explains why a concurrent insert can leave the old member in place. It reuses the prefixed keys and score-zero convention. The change adds no dependencies or new input or credential handling. Live hits incur no extra commands. Each ordinary orphan adds two sequential round trips for `ZREM` and `EXISTS`, after which successful cleanup saves a lookup on future listings.

### Verification

I verified a clean `review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1` before and after reviewing `main...review-head`. The offline `go test -count=1 -v ./weed/filer/redis2` build passed. Both prefix cases, the recreation test and the Redis TTL test skipped because live Redis was unavailable. The recreation test starts with a present value and assumes successful commands. The author reports before-and-after Redis results for deletion and TTL expiry. I could not independently reproduce them or run the broader build offline. I skipped condition inversion because the execution policy did not explicitly permit testing a disposable copy.
