## Review: fix(redis2): remove orphaned directory index members on listing

### Context

PR #10735 cleans up directory members after Redis expires or loses their value keys. Both findings below are regressions in the new cleanup path. The existing logical-expiry branch already deletes entries separately.

### Correctness

**Critical:** Replica lag can permanently hide a live entry. `weed/filer/redis2/universal_redis_store.go:245–247`

`RedisCluster2Store` allows replica reads through `useReadOnly` and `routeByLatency` (`redis_cluster_store.go:27–54`). After a successful insert, the directory replica can already show the name while the value replica still misses both `GET` and `EXISTS`. Cleanup removes the member on the primary and returns. Once replication catches up, direct lookup succeeds, but future listings have no member to check.

Use primary reads for the absence check and post-removal recheck, or skip cleanup when reads can hit replicas. Add a regression case with a current index and a lagging value replica.

**Critical:** A canceled listing can undo a successful recreation. `weed/filer/redis2/universal_redis_store.go:238–250`

If `InsertEntry` finishes between the miss and `ZREM`, its `ZAddNX` finds the old member. Once `ZREM` succeeds, cancellation makes both `EXISTS` and the compensating `ZAddNX` fail on the same context. The helper discards the write error. A lost `ZREM` reply can also bypass repair at line 239. The live value stays unlisted because `UpdateEntry` only writes the value and subsequent listings cannot discover the missing name.

Run reconciliation under a bounded context independent of request cancellation, including after an ambiguous removal error. Check the restore result, retry transient failures and surface unresolved repairs. Add a test that cancels the listing immediately after Redis applies `ZREM` and verifies the recreated name remains listed.

### Readability & Simplicity

The helper keeps the listing loop short. Its comment explains why a successful insert can leave the old member in place.

### Architecture

The repair belongs in redis2 and reuses the prefixed keys. The value and index can occupy different cluster slots, which limits the use of a two-key transaction. The change adds no dependencies or dead code.

### Security

The new commands pass keys and member names as Redis arguments. The cleanup runs only on the missing-value sentinel. Connection and decoding errors exit the listing loop.

### Performance

Each missing member adds two sequential Redis round trips for successful cleanup. Later listings avoid the stale lookup and log entry. Live entries incur no extra commands.

### Verification

Verified a clean `review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1` before and after testing. The merge-base was `db5a086d048c5c2d6e51e82bb070d20df04d688d`. `git diff --check main...review-head` passed.

The focused offline `go test -count=1 -v ./weed/filer/redis2` build passed. All Redis cases skipped because a live server was unavailable. The author reports before-and-after Redis results for deletion and TTL expiry. The recreation test starts with a live entry and assumes successful repair. The execution policy did not explicitly permit testing a disposable copy, so I skipped condition inversion.

### Verdict

**Request changes** — Both paths can leave a successfully written entry permanently absent from directory listings.
