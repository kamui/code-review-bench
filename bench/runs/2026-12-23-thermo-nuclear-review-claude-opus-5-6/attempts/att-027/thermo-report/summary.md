# Review of seaweedfs#10735: remove orphaned redis2 directory index members on listing

The change does what it intends for the ordinary TTL case on a single Redis master, and the recheck added in the second commit correctly handles a concurrent `InsertEntry`. However, removing the member turns two situations that used to be harmless into permanent loss of a live entry from directory listings. I reproduced both on the head, and neither occurs with the merge-base version of the store.

## Findings

### Orphan cleanup trusts replica reads, so replication lag permanently delists live entries

**Priority: High** (for `redis_cluster2` deployments that read from replicas; the default configuration is not affected)

**Location:** `weed/filer/redis2/universal_redis_store.go:237-251`, called from line 208.

`removeOrphanedDirectoryListMember` treats a missing value as proof that the entry is gone. Both checks behind that decision, the `GET` in `FindEntry` and the new `EXISTS` on line 245, are read-only commands. `RedisCluster2Store` shares this code and passes `routeByLatency` / `useReadOnly` to go-redis (`redis_cluster_store.go:49-50`). `routeByLatency` is documented in `weed/command/scaffold/filer.toml:289-290`, and go-redis turns on `ReadOnly` whenever it is set. In that mode `ClusterClient.cmdNode` can send `GET` and `EXISTS` to a replica, while `ZREM` always goes to a master.

The value key and the directory index key normally hash to different slots, so they can sit on different shards with independent replication lag. The failure sequence is:

1. `InsertEntry` writes the value on shard A's master and the member on shard B's master.
2. A listing sees the member on shard B, but its `GET` reaches a shard A replica that has not caught up and returns nil.
3. `ZREM` removes the member on shard B's master.
4. `EXISTS` goes to the same lagging replica and returns 0, so the function returns without restoring the member.

No concurrent write is needed during the listing. Listing a recently created file while the value shard's replica is behind is enough. Before this change the same stale read hid the file only until the replica caught up. Now the loss is permanent: later writes find the entry by path, so `Filer.CreateEntry` goes to `UpdateEntry` (`weed/filer/filer.go:271-277`), which never re-adds the member (`universal_redis_store.go:92-95`).

I reproduced this with the real `RedisCluster2Store.Initialize` path, `routeByLatency=true`, and a fake two-shard cluster with one lagging replica. On the head, the listing was `[]` during the lag, still `[]` after the replica caught up, and still `[]` after an `UpdateEntry`, while `FindEntry` succeeded. The command log showed `EXISTS` served by the replica. With the merge-base version of the store, the file reappeared once the replica caught up.

**Impact:** a live file stays readable by exact path but disappears from every listing. Code that relies on listings then acts on the wrong state: `IsDirectoryEmpty`, non-recursive directory deletion and the empty-folder cleaner can treat its parent as empty, and a recursive delete skips the file, leaving its metadata and chunks behind.

**Suggested fix:** make the removal decision from a master read, both before the `ZREM` and in the recheck after it, or skip the cleanup when the client is configured to read from replicas.

### An update in flight across a TTL expiry now leaves a live entry with no index member

**Priority: Medium** (needs a race, but the result is permanent and it affects the default configuration)

**Location:** `weed/filer/redis2/universal_redis_store.go:242-248`, together with `UpdateEntry` at lines 92-95.

The recheck after `ZREM` only protects a value that is recreated before `EXISTS` runs. That is sufficient for `InsertEntry`, which adds the member after writing the value. It is not sufficient for `UpdateEntry`, which only runs `SET` and relied on the member still being in the index. The failure sequence is:

1. A filer update reads a TTL entry with `FindEntry` and decides to update it.
2. Redis expires the value key.
3. A listing gets nil, runs `ZREM`, sees `EXISTS` return 0 and returns.
4. The update runs `SET`. The value is live again, with a re-armed TTL or none, but it has no index member.

The gap between steps 1 and 4 is not always tiny. The gRPC `UpdateEntry` handler calls `cleanupChunks` between its `FindEntry` and the store update (`weed/server/filer_grpc_server.go`), and that can resolve manifests and upload new manifest chunks over the network. `Filer.CreateEntry` has the same find-then-update shape when it overwrites an existing file. The filer's path lock does not help, because `ListDirectoryEntries` does not take it.

I replayed this order of operations against the real store code with a fake Redis server, deleting the value key to stand in for the expiry. On the head, `FindEntry` succeeded after the update but the listing was `[]`. With the merge-base version of the store, the listing was `[f]`, because the old code left the member in place. This is therefore a regression, not an existing race. The second commit's message notes that `UpdateEntry` does not re-add the member, but its fix covers only a recreate that lands before the recheck.

**Impact:** a file whose update was acknowledged is missing from all listings. Further overwrites also go through `UpdateEntry`, so it stays missing until it expires or is deleted and created again.

**Suggested fix:** have `UpdateEntry` run the same `ZAddNX` as `InsertEntry` after its `SET`, keeping the super-large-directory exception. That closes this ordering and lets any later write repair a lost member.

## What I checked

- **Concurrent `InsertEntry`:** safe with master reads. If its `ZADD` runs before the `ZREM`, its `SET` has already completed, so `EXISTS` sees the value and the member is restored. If its `ZADD` runs after the `ZREM`, it adds the member itself. Two listings running at once are also safe.
- **Concurrent `DeleteEntry`:** the restoring `ZADD` can recreate an orphan, but the next listing removes it.
- **Request cancellation:** `FilerStoreWrapper` detaches the context before calling the store, so a client disconnect cannot stop the cleanup between `ZREM` and `ZADD`.
- **Restore failures:** the result of the restoring `ZADD` is discarded. A Redis outage at exactly that point, during a concurrent recreate, would also lose the member. I did not raise this separately because it needs both events together.
- **Pagination, `keyPrefix`, super-large directories and path-specific stores:** no problems found. Paging is by name, not offset, and the prefixed index key is reused.
- **Security, feature gates and developer workflow:** no issues found. The new tests are skipped unless `RUN_REDIS_TESTS=1`.

One existing mismatch affects who is exposed to the first finding: the scaffold documents `readOnly`, but the code reads `useReadOnly`. Setting the documented `readOnly` key therefore has no effect, while `routeByLatency` works as documented.

## Test evidence

`go test ./weed/filer/redis2`, `go vet` and `gofmt` are clean, but no Redis server was available, so the pull request's own Redis tests were skipped. The two reproductions ran against a small in-process fake Redis, added through a Go build overlay outside the clone. They have not been run against a real Redis cluster.
