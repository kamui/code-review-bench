# Thermo Nuclear Review — `seaweedfs/seaweedfs#10735`

Reviewed diff `db5a086d048c5c2d6e51e82bb070d20df04d688d..6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1` (`weed/filer/redis2/universal_redis_store.go` and `weed/filer/redis2/universal_redis_store_test.go`), verified against `weed/filer/redis2/`, `weed/filer/`, and `github.com/redis/go-redis/v9@v9.21.0`. Offline `go test -v -count=1 ./weed/filer/redis2` builds and passes (tests skip cleanly when `RUN_REDIS_TESTS != 1`).

## Findings

### 1. [High] `RedisCluster2Store` with replica reads (`useReadOnly` or `routeByLatency`) permanently delists live entries

- **Priority**: High
- **Location**: `weed/filer/redis2/universal_redis_store.go:207-210`, `weed/filer/redis2/universal_redis_store.go:237-251`

**Evidence traced**:
1. `RedisCluster2Store` embeds `UniversalRedis2Store` (`weed/filer/redis2/redis_cluster_store.go:17-19`) and configures `redis.ClusterOptions{ReadOnly: readOnly, RouteByLatency: routeByLatency}` from `useReadOnly` and `routeByLatency` (`weed/filer/redis2/redis_cluster_store.go:40-41,48-58`).
2. In `github.com/redis/go-redis/v9@v9.21.0/osscluster.go:205-207`, setting `RouteByLatency: true` automatically enables `opt.ReadOnly = true` as well.
3. Whenever `c.opt.ReadOnly` is true, `go-redis` routes every Redis command marked `readonly` (`ZRANGEBYLEX`, `GET`, and `EXISTS`) to a replica via `slotReadOnlyNode` (`slotSlaveNode` / `slotClosestNode`) in `osscluster.go:2399-2405`, `osscluster.go:2429-2435`, `osscluster.go:2438-2451`, `osscluster.go:935-998`, and `osscluster_router.go:158`. Write commands (`SET`, `ZADD`, `ZREM`) always route to the slot master (`state.slotMasterNode(slot)`).
4. In `UniversalRedis2Store`, the value key `store.getKey(string(path))` (e.g., `/dir/file`) and directory index key `dirListKey` (`store.getKey(genDirectoryListKey(string(dirPath)))`, e.g., `/dir\x00`) do not share a Redis hash tag and therefore hash to different cluster slots, typically on different shards with independent asynchronous replication streams.
5. When `InsertEntry` creates a new entry (`universal_redis_store.go:56-74`), `SET /dir/file` writes to shard A's master and `ZAddNX /dir\x00 file` writes to shard B's master. If a subsequent `ListDirectoryEntries` reads `/dir\x00` from shard B (seeing `file`), and `FindEntry` (`GET /dir/file`, `universal_redis_store.go:99-102`) hits a lagging replica on shard A, `GET` returns `redis.Nil` -> `filer_pb.ErrNotFound`.
6. Previously, `ListDirectoryEntries` only logged and skipped `file` transiently until shard A's replica caught up. Now line 208 calls `removeOrphanedDirectoryListMember` (`universal_redis_store.go:237-251`), which issues `ZRem` to shard B's **master** (authoritatively deleting `file` from `/dir\x00`), and then runs `store.Client.Exists(ctx, store.getKey(string(path)))` (line 245). Because `EXISTS` is a read-only command, `ClusterClient` routes it to shard A's **lagging replica** again, returning `exists == 0, err == nil`, so line 246 returns early without restoring the member via `ZAddNX`.
7. The same replica-lag defect also breaks commit `6c8fde664`'s concurrent-recreation safeguard: if an entry genuinely expired and a concurrent `InsertEntry` recreates it on shard A's master before `ZRem` runs on shard B's master, `Exists` routed to a lagging replica on shard A returns `0` and leaves the recreated entry unindexed.

**Failure / breakage caused**:
Normal create-then-list operations (and concurrent recreations) on `redis_cluster2` with `useReadOnly = true` or `routeByLatency = true` silently and permanently delete live entries from their parent directory index on the master while the entry value remains intact in Redis. Because `Filer.CreateEntry` sees the existing value via `FindEntry` (`weed/filer/filer.go:242,276-277`) and dispatches to `UniversalRedis2Store.UpdateEntry` (`universal_redis_store.go:92-95`), which only calls `doInsertEntry` (`SET`) and never `ZAddNX`, subsequent overwrites never restore the index member. The live file becomes permanently invisible to directory listings (`ls`, S3 `ListObjects`, FUSE `readdir`), allows non-empty parent directory `rmdir` to succeed (`weed/filer/filer_delete_entry.go:83-92`), and leaks its Redis value key and volume data chunks on recursive directory deletion because `DeleteFolderChildren` only iterates `ZRangeByLex` (`universal_redis_store.go:151-167`).

To fix this safely on `RedisCluster2Store`, `removeOrphanedDirectoryListMember` (or the `ErrNotFound` branch) must verify key absence against the slot master (e.g., via `ClusterClient.MasterForKey`, `osscluster.go:2481`) rather than routing `Exists` through `store.Client` when replica reads are enabled, and should confirm absence on the master before issuing `ZRem` to avoid transiently hiding live entries under replica lag.

### 2. [Low] `removeOrphanedDirectoryListMember` ignores `ZRem` removed count (`0`), causing unnecessary `Exists` calls and potential ZSET key resurrection on `Exists` error

- **Priority**: Low
- **Location**: `weed/filer/redis2/universal_redis_store.go:237-251`

**Evidence traced**:
1. Line 238 calls `store.Client.ZRem(ctx, dirListKey, fileName).Err()`, discarding the `int64` count of removed members returned by `ZRem(...).Result()`.
2. When a directory is deleted concurrently (`DeleteFolderChildren` deletes child values at lines 159-167, then `DeleteEntry(dir)` calls `DEL dirListKey` at line 121), or when a child is already deleted by `DeleteEntry` (line 136) or another concurrent `ListDirectoryEntries`, `ZRem(ctx, dirListKey, fileName)` returns `0, nil` (Redis `ZREM` returns `0` without error on a missing key or missing member).
3. Because the function does not return early when `removed == 0`, it still executes `store.Client.Exists(ctx, store.getKey(string(path)))` at line 245.
4. If `Exists` returns any error (`err != nil`, e.g., timeout or transient shard failure on the value key's slot while `dirListKey`'s slot is reachable), line 246 (`if err == nil && exists == 0`) evaluates to false and line 250 runs `store.Client.ZAddNX(ctx, dirListKey, redis.Z{Score: 0, Member: fileName})`.

**Failure / breakage caused**:
When `ZRem` removed zero members (meaning this caller never removed anything from `dirListKey` and therefore could not have stripped a concurrently inserted entry's membership), a transient error on `Exists` causes `ZAddNX` to re-insert an already-deleted member or recreate the entire `dirListKey` ZSET key for an already-deleted directory, leaking an orphaned ZSET key in Redis. In addition, under concurrent listings of a directory containing expired/orphaned entries, all `N-1` losing listers that receive `removed == 0` from `ZRem` still issue redundant `EXISTS` round-trips. Checking `removed, err := store.Client.ZRem(ctx, dirListKey, fileName).Result(); if err != nil || removed == 0 { return }` avoids both issues without compromising the concurrent-insert safeguard.
