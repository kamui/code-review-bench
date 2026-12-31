## Review: seaweedfs/seaweedfs#10735 — Remove orphaned Redis2 directory index members on listing

### Verdict

**Request changes.** A listing can permanently hide a live file when a replica lags or cleanup fails after removing the index member.

### Context

I reviewed the clean local `review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1` against `main` using `main...review-head`. The change aims to reclaim stale names after Redis expires or deletes their values while preserving concurrent recreations.

### Correctness

**Critical: Require an authoritative read before pruning a cluster member.** `weed/filer/redis2/universal_redis_store.go:245–250`

With `useReadOnly` or `routeByLatency` enabled (`redis_cluster_store.go:53–54`), the directory slot can show a completed insert while a lagging value replica returns missing for both `GET` and `EXISTS`. `ZREM` writes to the directory primary. Once the replica catches up, the live value has no member and subsequent listings cannot discover it. `UpdateEntry` only writes the value.

Skip pruning when reads can go to replicas, or route the cleanup decision to the value primary. Cover a stale negative read with a live primary value.

**Critical: Protect a recreated entry when cleanup fails midway.** `weed/filer/redis2/universal_redis_store.go:238–250`

After a listing misses the value, `InsertEntry` can complete its `SET` and find the old member already present. If Redis applies `ZREM` but the reply is lost, line 239 exits without restoring the member. Cancellation after removal or a failed `ZAddNX` at line 250 can cause the same permanent omission. The new recreation test only exercises a successful restore.

Use an atomic conditional removal where the keys share a Redis node and slot. Skip unsupported cross-slot cleanup until it has a coordinated repair mechanism. Add a regression test that loses the `ZREM` reply after execution and checks the next listing with a fresh context.

Both regressions come from the new missing-value branch. The base already skipped missing values and separately removed logically expired entries.

### Readability and simplicity

The helper’s comment explains why a successful insert can require a repair. The test names describe the expected index behavior.

**Optional: Clean up test values independently of the directory index.** `weed/filer/redis2/universal_redis_store_test.go:38–42`

If a regression drops `alive` or `recreated` from the index, `DeleteFolderChildren` cannot find that non-expiring key, leaving it on the shared test server.

Register a direct `DEL` for each prefixed value key in `insertTestEntry` before attempting the insert.

### Architecture

The helper reuses the prefixed keys and score-zero convention. The store supports directory and value keys in different cluster slots, which limits where a two-key Lua script can run.

### Security

Redis commands use separate key and member arguments. The diff adds no credentials, authorization changes, or dependencies.

### Performance

Each missing value adds two sequential Redis commands on successful cleanup and a third if restoration is attempted. Subsequent listings avoid the per-name lookup and log for each removed orphan. Live entries incur no extra commands.

### Verification

The checkout was clean at the same ref before and after review. `git diff --check main...review-head` passed. The offline `go test -v -count=1 ./weed/filer/redis2` run compiled the package and passed with all Redis cases skipped. No live Redis was available. The author reported before-and-after results for deletion and TTL expiry. I could not reproduce those runs or exercise recreation locally. The execution policy did not explicitly permit testing a disposable checkout, so I skipped condition inversion.
