# Thermo-nuclear review: seaweedfs/seaweedfs#10735

Range reviewed: `db5a086d0..6c8fde664` (`main...review-head`), two files, +160 / -0.

The cleanup is sound for its main case: a single Redis or Sentinel master, with values that really have expired. It has one serious problem. It trusts reads that may come from a lagging replica, and turns a temporary miss into permanent loss of a live file from its directory listing. A second, much narrower race has the same outcome through `UpdateEntry`.

## Findings

### 1. Listing permanently drops live files from the directory index when Redis Cluster replica reads are enabled

**Priority: High (P1) for `redis_cluster2` deployments with `routeByLatency = true` or `useReadOnly = true`; the default configuration is not affected.**

**Location:** `weed/filer/redis2/universal_redis_store.go`, lines 205-211 (call site) and 237-251 (`removeOrphanedDirectoryListMember`).

**What goes wrong.** The new cleanup treats a `redis.Nil` from `FindEntry` as proof that the value was deleted or expired. That does not hold when reads go to replicas. A replica that has not yet received the `SET` also returns nil. The cleanup then sends `ZREM` to the index's master, and the `EXISTS` meant to catch a live value is itself a read-only command, so it can go to the same lagging replica and return 0. The restoring `ZAddNX` is skipped and a live file loses its index member.

**Evidence traced.** `redis_cluster_store.go:40-41,53-54` passes `useReadOnly` and `routeByLatency` into `redis.ClusterOptions`, and `RedisCluster2Store` embeds this store. In the pinned go-redis v9.21.0, `RouteByLatency` forces `ReadOnly = true` (`osscluster.go:205-206`), and `cmdNode` / `cmdNodeWithShardPicker` send read-only commands to `slotReadOnlyNode` (`osscluster.go:2399-2403,2429-2433`). That covers `GET`, `ZRANGEBYLEX` and `EXISTS`; `ZREM` goes to the master. The value key and the `<dir>\x00` index key normally hash to different slots, so their shards replicate independently and a listing can see the member before the value's replica has the value.

I reproduced this with a scratch overlay test against an in-process fake two-shard cluster, using the real go-redis `ClusterClient` with `ReadOnly: true`. Replication was paused on the value shard only, eight files were inserted, and the directory was listed once. The command trace was `GET nil on replica`, `ZREM on master`, `EXISTS=false on replica`. After the replica caught up, the head listed 5 of 9 live entries. The merge-base code, run through the same test, listed all 9. With master reads the head also listed all 9.

**Impact.** Before this change, replica lag hid a file for one listing and the next listing showed it. Now one listing during the lag makes the loss permanent. The file still opens by exact path but is missing from every listing. Overwriting it does not repair it, because `Filer.CreateEntry` finds the existing entry and calls `UpdateEntry`, which never adds the index member. Deletion is affected too: the non-empty check and chunk collection in `doBatchDeleteFolderMetaAndData` (`weed/filer/filer_delete_entry.go`) and the store's `DeleteFolderChildren` all enumerate through this index. A non-recursive delete can therefore treat a directory holding such a file as empty, and a recursive delete leaves the file's value key and chunks behind.

**Suggested direction.** Confirm absence on the value key's master before the `ZREM`, and use the master for the recheck after it as well. Changing only the `EXISTS` to a master read would restore the member in the normal case, but would still remove it briefly each time. If the master cannot be consulted, leave the member in place.

### 2. An update that lands after the cleanup leaves a live entry with no index member

**Priority: Low (P3). The race is narrow, but the result is permanent and the base code did not have it.**

**Location:** `weed/filer/redis2/universal_redis_store.go`, lines 237-251 (`removeOrphanedDirectoryListMember`), interacting with the unchanged `UpdateEntry` at lines 92-95.

**What goes wrong.** The recheck handles a value that reappears before `EXISTS`, and relies on a later writer running its own `ZAddNX`. `InsertEntry` does that. `UpdateEntry` only calls `doInsertEntry`, which is a bare `SET`. If the value expires or is evicted after the filer has read the entry, and a listing completes its `GET`, `ZREM` and `EXISTS` before the filer's `UpdateEntry` writes, the value is recreated with no index member.

**Evidence traced.** The filer chooses update over insert from an earlier read. `Filer.CreateEntry` (`weed/filer/filer.go`) calls `FindEntry` and then `UpdateEntry` when an old entry was found. The gRPC `UpdateEntry` handler (`weed/server/filer_grpc_server.go`) calls `FindEntry`, then `cleanupChunks`, which may upload manifest chunks, and only then updates. The entry lock does not help, because listings do not take it and it is local to one filer. `UpdateEntry` preserves `Crtime`, so an entry that keeps the same TTL is already logically expired and nothing is lost. The harmful cases are updates that clear or extend the TTL, such as overwriting a TTL file with a non-TTL one or the handler setting `TtlSec = 0` for remote entries, and values removed by `maxmemory` eviction.

I replayed the ordering at the store level: insert with a TTL, drop the value key, list, then `UpdateEntry` with `TtlSec = 0`. On the head, `FindEntry` succeeds and the listing is empty. On the merge-base, the listing still contains the entry, because the stale member was never removed.

**Impact.** The updated file is readable by path but missing from listings and from index-driven deletes. Further updates do not repair it. The second commit's message notes that `UpdateEntry` does not re-add the member, but the fix covers only the `InsertEntry` ordering.

**Suggested direction.** Have `UpdateEntry` also issue the idempotent `ZAddNX`, with the same super-large-directory guard as `InsertEntry`. This costs one extra command per update.

## What was checked and found sound

- **Concurrent `InsertEntry` with master reads.** The value is written before the member is added. If the value is back by the time of `EXISTS`, the member is restored. If it is written later, the insert's own `ZAddNX` runs after the `ZREM` and succeeds. Two concurrent listers also converge.
- **Concurrent `DeleteEntry`.** The restore can re-add a member for a value that was just deleted. That is only an orphan, and the next listing removes it.
- **Errors and cancellation.** Transient `GET` errors are wrapped, so they do not match the `ErrNotFound` identity check. An `EXISTS` error falls through to the restore. The filer's store wrapper strips cancellation before listing, so a client disconnect cannot interrupt the cleanup between `ZREM` and `ZAddNX`.
- **Key construction, pagination and super-large directories.** `keyPrefix` is applied to both keys. Listing continues from a name rather than an offset, so removing members does not skip entries. Super-large directories have no index members, so the new code is not reached.
- **Security, feature gates and developer workflow.** The change adds no new input surface, gate or build requirement. The new tests are opt-in through `RUN_REDIS_TESTS=1`.

## Verification and limits

- `go vet ./weed/filer/redis2` is clean and `go test ./weed/filer/redis2` reports ok, but every new test skipped because no Redis server was available. The PR's own live-Redis results were not reproduced here.
- The reproductions ran through a Go build overlay from the work directory, on both the head and the merge-base store code. They used a fake Redis cluster, not a real one, so they show the client's routing and the store's logic but not how often real replication lag triggers the first finding.
- The clone was not modified.
