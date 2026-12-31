## Review: fix(redis2): remove orphaned directory index members on listing

### Context

Reviewed `main...review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1` against merge-base `db5a086d048c5c2d6e51e82bb070d20df04d688d`. The change fixes the pre-existing leak of names whose values disappeared. The three visibility failures below are regressions in the new missing-value branch.

### Correctness

**Critical:** `weed/filer/redis2/universal_redis_store.go:245–247` — **A stale replica can cause permanent removal of a live name.** `redis_cluster_store.go:49–58` allows replica reads through `useReadOnly` or `routeByLatency`. The directory shard can already show a completed insert while a lagging value replica returns both `GET` nil and `EXISTS` zero. `ZREM` changes the primary, so the name stays missing after replication catches up. Require a primary read of the prefixed value key before accepting absence, or skip cleanup when reads can hit replicas. Test with the two shards at different replication positions.

**Critical:** `weed/filer/redis2/universal_redis_store.go:208` — **An overwrite can finish after cleanup and leave the new value unlisted.** `FilerServer.UpdateEntry` reads the old entry before processing chunks and writing it back (`weed/server/filer_grpc_server.go:643–674`). Redis can expire the old value during that interval. If listing removes the member and observes `EXISTS == 0` before the write, Redis2’s `UpdateEntry` only performs `SET` (lines 92–95). Even an overwrite that clears the TTL then succeeds without restoring the name. Reuse `InsertEntry`’s index maintenance for updates, preserving the super-large-directory exemption. Test an update that completes after expiry and cleanup.

**Critical:** `weed/filer/redis2/universal_redis_store.go:238–250` — **A failed repair can hide a successfully recreated file.** After a listing miss, a concurrent insert can complete with a no-op `ZADD NX` because the old member still exists. If Redis applies `ZREM` but the client loses the reply and exhausts retries, the helper returns immediately. If removal succeeds and the restoring `ZADD NX` fails, its error is ignored. In either case, later listings have no member to revisit. Use atomic check-and-remove where the keys share a slot. For separate slots, treat an ambiguous removal as possibly applied, check restoration errors and retain a retryable repair record until membership is reconciled. Test both failure paths.

**Consider:** `weed/filer/redis2/universal_redis_store_test.go:19–21` — **Run orphan and recreation assertions without a Redis server.** Every case skips by default, so inverting `exists == 0` to `exists != 0` still passed the package suite. The live recreation case also uses only the empty prefix. Add a small `redis.UniversalClient` test double that checks both outcomes with `sw:`. Keep the live tests for Redis expiry and command semantics.

### Readability and simplicity

The helper keeps the listing loop short. Its comment explains why a successful insert can leave the existing member unchanged.

### Architecture

The repair belongs in Redis2 and reuses the prefixed keys. The value and index can occupy different cluster slots, which rules out a single two-key Lua script for all deployments.

### Security

The new commands pass keys and members as Redis arguments. No new credentials, dependencies or authorization changes were introduced.

### Performance

Each successfully removed orphan adds two serial round trips, `ZREM` and `EXISTS`, on the first scan. Later scans avoid the orphan’s `GET` and log entry. Live entries take the existing path.

### Verification

- `git status --short` was empty and `git rev-parse HEAD` matched the reviewed SHA before and after testing. `git diff --check`, the Redis2 build and `go vet` passed.
- `go test -count=1 -v ./weed/filer/redis2` passed with all four Redis cases skipped. No live Redis server was available. The condition inversion used a disposable Go overlay in the private work directory. I restored the copy and verified it matched the checkout.
- With a separate offline test double, the base retained the orphan and the head removed it. Both preserved ordinary recreation. Only the head lost listing visibility under simulated replica lag, a late update, a lost removal reply and a failed restore. Direct lookup still succeeded in all four cases. The double also caught the inverted condition in both the orphan and recreation cases.

### Verdict

**Request changes** — A directory listing can leave a successfully written file reachable by path but absent from subsequent listings.
