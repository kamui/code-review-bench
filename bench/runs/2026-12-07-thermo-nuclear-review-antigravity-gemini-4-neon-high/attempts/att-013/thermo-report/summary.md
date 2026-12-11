# Thermo Nuclear Review: `seaweedfs/seaweedfs#10735`

**Range:** `db5a086d048c5c2d6e51e82bb070d20df04d688d..6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1` (`main...review-head`)
**Files changed:** `weed/filer/redis2/universal_redis_store.go` (+17/-0), `weed/filer/redis2/universal_redis_store_test.go` (+143/-0)
**Tests run:** `go test -v -count=1 ./weed/filer/redis2` (compiles cleanly; all live-Redis tests skip when `RUN_REDIS_TESTS != 1`, as expected without a local Redis server)

## Findings

### 1. [High] `redis_cluster2` with `useReadOnly` or `routeByLatency` permanently deletes live directory index members on cross-shard replica lag

- **Priority:** High
- **Location:** `weed/filer/redis2/universal_redis_store.go:207-211`, `weed/filer/redis2/universal_redis_store.go:237-251`
- **Evidence traced:**
  - `RedisCluster2Store` embeds `UniversalRedis2Store` (`weed/filer/redis2/redis_cluster_store.go:17-19`) and configures `redis.NewClusterClient` with `ReadOnly` from `useReadOnly` and `RouteByLatency` from `routeByLatency` (`weed/filer/redis2/redis_cluster_store.go:40-41,48-58`).
  - In `github.com/redis/go-redis/v9@v9.21.0`, setting `RouteByLatency` also sets `opt.ReadOnly = true` (`osscluster.go:205-207`). Whenever `c.opt.ReadOnly` is enabled, `ClusterClient.cmdNode` routes any command marked `readonly` by Redis (`command.go:5082`) to `slotReadOnlyNode(state, slot)` — `slotSlaveNode` or `slotClosestNode` (`osscluster.go:935-1004,2399-2405`) — while write commands always route to `state.slotMasterNode(slot)`.
  - `ZRANGEBYLEX`, `GET`, and `EXISTS` are all Redis `readonly` commands; `SET`, `ZADD`, and `ZREM` are write commands.
  - Because `dirListKey` (`<keyPrefix><dir>\x00`) and the entry value key (`<keyPrefix><dir>/<fileName>`) do not share a Redis `{...}` hash tag, they hash to different Redis Cluster slots (typically different shards with independent asynchronous replication streams).
  - When `InsertEntry` (`universal_redis_store.go:56-74`) creates a new entry, `SET <valueKey>` writes to Master A (async-replicated to Replica A) and `ZADD NX <dirListKey> 0 <fileName>` writes to Master B (async-replicated to Replica B).
  - If `ListDirectoryEntries` runs while Replica A lags behind Master A but Replica B (or Master B under `routeByLatency`) already has `<fileName>`:
    1. `ZRangeByLex` (`universal_redis_store.go:189-194`) returns `<fileName>`.
    2. `FindEntry` (`universal_redis_store.go:97-102,203`) sends `GET <valueKey>` to Replica A, receives `redis.Nil`, and returns `filer_pb.ErrNotFound`.
    3. `removeOrphanedDirectoryListMember` (`universal_redis_store.go:238`) sends `ZREM <dirListKey> <fileName>` — a write command — to **Master B**, removing `<fileName>` from the authoritative directory index.
    4. `removeOrphanedDirectoryListMember` (`universal_redis_store.go:245`) then sends `EXISTS <valueKey>` — a `readonly` command — back to **Replica A** (still lagging behind Master A), which returns `0, nil`.
    5. Line 246 (`if err == nil && exists == 0 { return }`) returns without calling `ZAddNX`.
- **Failure / Impact:**
  - Once Replica A catches up, the value key exists on Shard A while its member has been permanently deleted from `<dirListKey>` on Master B (and replicated as deleted to Replica B).
  - The newly inserted, valid entry becomes permanently invisible to `ListDirectoryEntries` (S3 listings, FUSE `readdir`, directory traversals), and `UpdateEntry` (`universal_redis_store.go:92-95`) never re-adds the ZSET member.
  - Because `DeleteFolderChildren` (`universal_redis_store.go:151-167`) and `doBatchDeleteFolderMetaAndData` (`weed/filer/filer_delete_entry.go:81-141`) rely on `dirListKey`/`ListDirectoryEntries`, non-recursive `rmdir` can treat the directory as empty and remove it while the file's value key remains live, and recursive deletion misses the entry altogether, permanently leaking both its Redis value key and its volume server chunks.
  - This is a direct regression from `main`, where `ErrNotFound` in `ListDirectoryEntries` did not mutate `dirListKey` and replication lag only caused a transient stale read.
  - When `store.Client` is a `*redis.ClusterClient`, existence checks for orphan verification should query the key's master node (`MasterForKey`, `osscluster.go:2481-2488`) both before and after `ZRem` (or skip lazy orphan removal when read-only replica routing is active).

### 2. [Medium] Non-atomic `ZRem` → `Exists` → `ZAddNX` briefly hides concurrently recreated entries and permanently drops them if `ZAddNX` fails

- **Priority:** Medium
- **Location:** `weed/filer/redis2/universal_redis_store.go:237-251`
- **Evidence traced:**
  - When `InsertEntry` recreates `path` after `FindEntry` (`universal_redis_store.go:203`) returns `filer_pb.ErrNotFound` and before `ZRem` (`universal_redis_store.go:238`) executes, `InsertEntry`'s `ZAddNX` (`universal_redis_store.go:68`) is a no-op because the orphaned member is still present in `dirListKey`, and `InsertEntry` returns `nil` (entry committed).
  - `removeOrphanedDirectoryListMember` then removes the live entry's member via `ZRem` (line 238), issues a separate `Exists` round-trip (line 245), and only then attempts to put the member back via `store.Client.ZAddNX(ctx, dirListKey, redis.Z{Score: 0, Member: fileName})` (line 250).
  - Line 250 ignores the returned `*redis.IntCmd` error completely (no retry, no logging). Note that unlike a failed `ZRem` — which leaves the orphan in the ZSET so the next listing retries cleanup — a failed compensating `ZAddNX` is **not** self-healing because the member is already gone from `dirListKey` and no future listing will visit `fileName` again.
  - In addition, `UniversalRedis2Store` is shared by single-instance `redis2` and `redis2_sentinel` (`redis_store.go:18`, `redis_sentinel_store.go:18`), where `store.Client` is a `*redis.Client` and both keys reside on the same Redis instance (so an atomic Lua script checking `EXISTS` before `ZREM` is available and would not hit `CROSSSLOT`).
- **Failure / Impact:**
  - **Transient disappearance and empty-directory deletion race:** Between `ZRem` (line 238) and `ZAddNX` (line 250), concurrent `ListDirectoryEntries` calls omit the already-committed entry. If it is the only child in the directory, concurrent emptiness checks — such as `Filer.IsDirectoryEmpty` called by `DeleteEmptyParentDirectories` (`weed/filer/filer.go:558-592`) or non-recursive `doBatchDeleteFolderMetaAndData` (`weed/filer/filer_delete_entry.go:83-92`) — observe an empty directory and can delete the parent directory while the live child exists.
  - **Silent permanent index loss on `ZAddNX` failure:** If the restoring `ZAddNX` at line 250 fails (transient network error, write timeout, Redis failover, or process crash/restart between lines 238 and 250), the live entry's directory index member is silently and permanently lost (until another `InsertEntry` on the exact same path, since `UpdateEntry` does not touch `dirListKey`). Even checking/logging the `ZAddNX` error (and using an atomic Lua script when not on `*redis.ClusterClient`) would close or surface this failure mode.

### 3. [Low] Ignoring `ZRem`'s removed count (`0`) lets a no-op cleanup re-insert already-deleted members or resurrect a deleted directory's ZSET

- **Priority:** Low
- **Location:** `weed/filer/redis2/universal_redis_store.go:238-250`
- **Evidence traced:**
  - Line 238 calls `store.Client.ZRem(ctx, dirListKey, fileName).Err()`, discarding the integer count of removed members.
  - `ZRem` returns `(0, nil)` whenever `fileName` was already removed from `dirListKey` (e.g., by a concurrent `ListDirectoryEntries`, by `DeleteEntry` on the child at line 136, or by `DeleteEntry` on the parent directory deleting `dirListKey` at line 121).
  - Because `removed == 0` does not return early, execution still runs `Exists(ctx, store.getKey(string(path)))` (line 245). If `Exists` returns an error (`err != nil`, e.g., a transient error on the value key's shard while the directory index's shard is reachable), `if err == nil && exists == 0` (line 246) is false and line 250 executes `ZAddNX(ctx, dirListKey, ...)`. The same occurs if a brief recreate-then-delete sequence lets `Exists` observe `1` before `DeleteEntry` removes the entry/directory and `ZAddNX` lands afterward.
- **Failure / Impact:**
  - A cleanup call that removed nothing (`removed == 0`) wastes an extra `Exists` round-trip and can spuriously re-insert an already-deleted member into `dirListKey` — or, if the parent directory itself was deleted (`Del(dirListKey)`), recreate the deleted directory's `<dir>\x00` ZSET key in Redis as a leaked key containing a dangling orphan member.
  - Checking `removed, err := store.Client.ZRem(ctx, dirListKey, fileName).Result(); if err != nil || removed == 0 { return }` avoids both the redundant `Exists` call and spurious resurrection without affecting concurrent-recreate safety (any `InsertEntry` whose `ZAddNX` was a no-op because of the pre-existing member could only have lost its member to the `ZRem` call that actually received `removed == 1`).

## DevEx & Feature Gate Check

- **DevEx:** `weed/filer/redis2/universal_redis_store_test.go` gates live-Redis tests behind `RUN_REDIS_TESTS=1` (with `REDIS_ADDR` defaulting to `127.0.0.1:6379`) and skips cleanly by default, matching existing store tests (`tarantool_store_test.go`). No build, dependency, or workflow regressions found.
- **Feature Gates:** None affected by this change.
