# Thermo Nuclear Review — `seaweedfs/seaweedfs#10735`

**Scope:** `db5a086d048c5c2d6e51e82bb070d20df04d688d..6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1` (`weed/filer/redis2/universal_redis_store.go`, `weed/filer/redis2/universal_redis_store_test.go`).

**Verification:** Inspected the diff and surrounding `redis2`, `filer`, and `go-redis/v9` code paths; ran `go test -count=1 -v ./weed/filer/redis2` offline (compiled and skipped live-Redis tests cleanly).

---

## Findings

### 1. [High] `RedisCluster2Store` with `useReadOnly` or `routeByLatency` permanently unindexes live entries under replication lag

**Location:** `weed/filer/redis2/universal_redis_store.go:237-251` (called from `weed/filer/redis2/universal_redis_store.go:207-211`)

**Evidence traced:**
- `RedisCluster2Store` embeds `UniversalRedis2Store` (`weed/filer/redis2/redis_cluster_store.go:17-19`) and configures `redis.ClusterOptions{ReadOnly: readOnly, RouteByLatency: routeByLatency}` from `useReadOnly` and `routeByLatency` (`redis_cluster_store.go:27-28,40-41,49-58`; `routeByLatency` is documented in `weed/command/scaffold/filer.toml:290`).
- In `go-redis/v9`, setting either `ReadOnly: true` or `RouteByLatency: true` enables `opt.ReadOnly = true` (`osscluster.go:205-207`). With `opt.ReadOnly` enabled, `ClusterClient` routes Redis `readonly` commands (`ZRANGEBYLEX`, `GET`, and `EXISTS`) to a replica or closest node via `slotReadOnlyNode` (`osscluster.go:2399-2405,2429-2451`, `osscluster_router.go:158`), whereas write commands (`SET`, `ZADD`, `ZREM`) always route to `state.slotMasterNode(slot)`.
- As commit `6c8fde664` notes, a value key (`<keyPrefix><dir>/<file>`) and its parent directory index (`<keyPrefix><dir>\x00`) hash to different Redis Cluster slots and typically live on different shards with independent asynchronous master-to-replica replication streams.
- Trace of a normal `InsertEntry` followed by `ListDirectoryEntries` (even for non-TTL entries):
  1. `InsertEntry` (`universal_redis_store.go:56-74`) writes `SET <dir>/<file>` to Master A and `ZADD NX <dir>\x00 0 <file>` to Master B, then returns `nil`.
  2. Master B replicates `<dir>\x00` to Replica B before Master A finishes replicating `<dir>/<file>` to Replica A (or under `routeByLatency`, `<dir>\x00` is read from Master B while `<dir>/<file>` is read from Replica A).
  3. `ListDirectoryEntries` reads `<file>` from `ZRangeByLex`, then `FindEntry` (`universal_redis_store.go:99-102`) executes `GET <dir>/<file>` on Replica A, receives `redis.Nil`, and returns `filer_pb.ErrNotFound`.
  4. `ListDirectoryEntries` invokes `removeOrphanedDirectoryListMember` (`universal_redis_store.go:208,237-251`), which executes `ZRem` against **Master B** (deleting `<file>` from the authoritative directory ZSET) and then executes `Exists` against **Replica A** (still routed to the lagging replica because `EXISTS` is a read-only command). Replica A returns `exists == 0`, so `removeOrphanedDirectoryListMember` returns at line 247 without calling `ZAddNX`.

**Failure / Breakage:**
Before this PR, replica lag on `FindEntry` only caused `<file>` to be skipped in that single stale listing; once Replica A caught up milliseconds later, `<file>` appeared normally in all subsequent listings. With this PR, normal cross-shard replication lag turns transient read staleness into **permanent directory-index corruption**: `<dir>/<file>` remains live on Master A and Replica A (`FindEntry` and `UpdateEntry` succeed, and non-TTL entries live indefinitely), while `<file>` has been permanently removed from `<dir>\x00` on Master B (and replicated as deleted to Replica B). The live entry becomes permanently invisible to `ListDirectoryEntries` and is missed by `DeleteFolderChildren` (`universal_redis_store.go:151-167`), which iterates `ZRangeByLex` on `<dir>\x00`. For the same reason, `Exists` reading from a lagging replica also defeats commit `6c8fde664`'s concurrent-recreation guard when `InsertEntry` recreates `<dir>/<file>` on Master A between `FindEntry` and `ZRem`.

---

### 2. [Medium] Concurrent `UpdateEntry` straddling TTL expiry and `ListDirectoryEntries` leaves a live entry permanently unindexed

**Location:** `weed/filer/redis2/universal_redis_store.go:237-251`

**Evidence traced:**
- The comment in `removeOrphanedDirectoryListMember` (`universal_redis_store.go:242-244`) and commit `6c8fde664` assume that any concurrent writer recreating the value after `Exists` returns `0` will subsequently add the member via `InsertEntry`'s `ZAddNX`.
- However, `UniversalRedis2Store.UpdateEntry` (`universal_redis_store.go:92-95`) only calls `store.doInsertEntry(ctx, entry)` (`SET <path> <value> EX <TtlSec>`) and **never** calls `ZAddNX`.
- Multiple production paths perform `FindEntry` followed by `Store.UpdateEntry` on entries that may carry a TTL:
  - `Filer.CreateEntry` (`weed/filer/filer.go:240-281,376-398`) calls `f.FindEntry(ctx, entry.FullPath)` at line 242 and, when `oldEntry != nil`, overwrites via `f.UpdateEntry` -> `f.Store.UpdateEntry` (e.g., overwriting an expiring file with `TtlSec = 0` or an extended TTL).
  - `Filer.maybeLazyListFromRemote` (`weed/filer/filer_lazy_remote_listing.go:96-120`, part of the lazy remote-listing flow cited by the PR) calls `f.Store.FindEntry` at line 96 and, when `existingEntry != nil`, writes back via `f.Store.UpdateEntry` at line 118.
- Trace on any `redis2` deployment (including single-node Redis):
  1. Entry `/dir/foo` has `TtlSec > 0`. Writer A calls `FindEntry("/dir/foo")` immediately before Redis expires the key and observes `oldEntry != nil`.
  2. Redis expires `/dir/foo`.
  3. Concurrent `ListDirectoryEntries("/dir")` reads `"foo"` via `ZRangeByLex`, gets `filer_pb.ErrNotFound` from `FindEntry`, and calls `removeOrphanedDirectoryListMember`, which runs `ZRem` (removing `"foo"`), observes `Exists == 0`, and returns without calling `ZAddNX`.
  4. Writer A executes `store.UpdateEntry` -> `doInsertEntry` -> `SET /dir/foo <new value>` (potentially with `TtlSec = 0`, making it permanent, or a refreshed TTL), without calling `ZAddNX`.

**Failure / Breakage:**
Before this PR, `ListDirectoryEntries` did not `ZRem` `"foo"` on `ErrNotFound`, so Writer A's `UpdateEntry` left `/dir/foo` visible in directory listings. After this PR, `/dir/foo` is written as a live value key in Redis (`FindEntry` returns it), but `"foo"` was removed from `/dir\x00` and `UpdateEntry` does not restore it, leaving the updated entry permanently invisible to `ListDirectoryEntries` and orphaned from `DeleteFolderChildren`.

---

### 3. [Low] Ignoring `ZRem`'s removed count lets a transient `Exists` error recreate a deleted directory's index key

**Location:** `weed/filer/redis2/universal_redis_store.go:237-251`

**Evidence traced:**
- `removeOrphanedDirectoryListMember` (`universal_redis_store.go:238-240`) calls `store.Client.ZRem(ctx, dirListKey, fileName).Err()` and discards the removed-member count returned by `ZRem`.
- If `ZRem` returns `0` (with `err == nil`), this call did not remove `fileName` — for example because a concurrent `DeleteEntry(dirPath)` already deleted the entire `dirListKey` (`universal_redis_store.go:121`), or `DeleteEntry(path)` / another concurrent listing already removed `fileName`.
- Even when `ZRem` removed `0` members, execution proceeds to `store.Client.Exists(ctx, store.getKey(string(path))).Result()` (line 245). Because line 246 only returns on `err == nil && exists == 0`, any transient `Exists` error (`err != nil`, e.g., a timeout or failover on the value key's shard in `RedisCluster2Store` while `dirListKey`'s shard remains healthy) falls through to line 250 and executes `ZAddNX(ctx, dirListKey, redis.Z{Score: 0, Member: fileName})`.

**Failure / Breakage:**
When `dirPath` has just been deleted by `DeleteEntry(dirPath)` (removing `dirListKey` and `dirPath` from its parent), a concurrent listing that saw `fileName` before deletion and hits an `Exists` error will recreate the deleted `<dir>\x00` ZSET key in Redis containing the dead `fileName`. Because the deleted directory is no longer referenced from its parent, that recreated index key is never listed or deleted again and leaks permanently in Redis (and in the non-deleted directory case, it can resurrect a member cleanly deleted by `DeleteEntry(path)`). Checking `removed, err := store.Client.ZRem(...).Result(); if err != nil || removed == 0 { return }` avoids both the stray `ZAddNX` and an unnecessary `Exists` round-trip when another caller already removed the member.
