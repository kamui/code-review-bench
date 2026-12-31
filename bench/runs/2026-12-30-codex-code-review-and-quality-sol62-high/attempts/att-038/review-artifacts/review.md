## Review: fix(redis2): remove orphaned directory index members on listing

### Context

The change removes stale names from Redis directory indexes and tries to restore names recreated during cleanup. Both findings below are regressions in the new missing-value branch.

### Correctness

**Critical:** Use the primary to confirm that a value is missing — `weed/filer/redis2/universal_redis_store.go:245`

`redis_cluster2` supports `useReadOnly` and `routeByLatency` (`redis_cluster_store.go:53–54`). A listing can see a new member on the directory shard while both `GET` and `EXISTS` read a lagging replica on the value shard. `ZREM` runs on the primary. When the replica catches up, the live value is still absent from every subsequent listing because `UpdateEntry` only writes the value.

Route the post-removal check to the value’s primary or skip cleanup when replica reads are enabled. Add a test where the replica reports a miss while the primary holds a live entry.

**Critical:** Protect index restoration from listing cancellation — `weed/filer/redis2/universal_redis_store.go:238`

After `FindEntry` misses, a concurrent `InsertEntry` can complete with a no-op `ZAddNX` because the old member still exists. If the caller cancels just after `ZREM` succeeds, `EXISTS` and the fallback `ZAddNX` both use the canceled context. The helper discards the restore error at line 250. Future listings cannot retry the repair because the member they iterate is gone.

Run removal and reconciliation with a bounded context detached from request cancellation. Handle ambiguous removal errors and retry failed restores independently of the listing. Add a deterministic test that cancels the caller after Redis applies `ZREM` and verifies that a fresh listing still finds the recreated entry.

### Readability & Simplicity

The helper keeps the listing loop short. Its comment explains why a successful insert may leave the existing member in place.

### Architecture

The helper reuses the prefixed keys and score-zero index convention. The directory and value keys can occupy different cluster slots, which rules out a single cross-key Lua script for general cluster use.

### Security

The change uses parameterized Redis commands and introduces no credentials or new dependencies. I found no authorization or input-handling regression.

### Performance

Each confirmed orphan adds two sequential round trips for `ZREM` and `EXISTS`. Later listings avoid the stale lookup. The existing page limit still applies before filtering, so the first cleanup pass can return a short page.

### Verification

I verified a clean `review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1` before and after testing. The merge-base was `db5a086d048c5c2d6e51e82bb070d20df04d688d`. `git diff --check main...review-head` passed.

`go test -v -count=1 ./weed/filer/redis2` built the package and passed with all four Redis cases skipped because a live server was unavailable. The packet reports before-and-after results for deletion and TTL expiry. The recreation test checks successful restoration on one server. I skipped condition inversion because the execution policy did not explicitly permit testing a disposable copy.

### Verdict

**Request changes** — A listing can permanently hide a successfully inserted entry under replica lag or request cancellation.
