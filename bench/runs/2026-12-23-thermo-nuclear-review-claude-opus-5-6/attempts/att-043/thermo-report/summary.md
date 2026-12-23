# Thermo-nuclear review: seaweedfs#10735 (`main...review-head`, head `6c8fde664`)

The change does what it says on a store that reads from the Redis master: orphaned index members are removed on listing, and an `InsertEntry` that races with the removal keeps its member. It is not safe when `redis_cluster2` reads from replicas. There, one listing during replication lag permanently hides a live entry. I would fix finding 1 before relying on this in such clusters. Finding 2 is a much narrower race.

## Findings

### 1. [P1, only with replica reads] Listing through a lagging replica permanently removes live entries from the directory index

**Location:** `weed/filer/redis2/universal_redis_store.go:207-210` and `:237-251`

**Evidence.** `removeOrphanedDirectoryListMember` treats a nil `GET`, then a zero `EXISTS`, as proof that the value is gone. `RedisCluster2Store` embeds this store and passes `useReadOnly` and `routeByLatency` to go-redis (`redis_cluster_store.go:27-28`, `:53-54`). `routeByLatency` is a documented option (`weed/command/scaffold/filer.toml:290`), and go-redis v9.21.0 turns on `ReadOnly` whenever it is set (`osscluster.go:205-206`). `cmdNode` then sends read-only commands to a replica or the closest node, and writes to the master. So `GET` and `EXISTS` can both be answered by the same stale replica, while `ZREM` runs on the master. The value key and the index key hash to different slots, so the index can already show the new member while the value's replica is still behind. The recheck added in the second commit does not help, because it asks the lagging replica again.

**Failure.** A client creates `/d/live`, and `/d` is listed before the value reaches the replica. `GET` returns nil, `ZREM` removes the member on the master, `EXISTS` returns 0, and the helper returns without restoring it. After the replica catches up, the file still opens by path but never appears in a listing. Overwriting it does not repair this: `Filer.CreateEntry` finds the entry and calls `UpdateEntry` (`weed/filer/filer.go:277`), which never touches the index. If the entry is a directory, its whole subtree drops out of traversal. Code that trusts listings is then wrong too: the non-empty check on directory deletion (`weed/filer/filer_delete_entry.go:83-91`) can pass, and `volume.fsck` builds its in-use chunk set from a listing-based traversal, so its opt-in purge can delete the file's chunks. Before this PR the same lag hid the entry for one listing only.

I reproduced this with the real `RedisCluster2Store` and go-redis against an in-memory fake master and replica, with 200 ms of lag on value keys. With `useReadOnly=true`, the entry was still missing from listings after the replica caught up, although `FindEntry` succeeded. The base code listed it again. With `useReadOnly=false`, the head code was correct.

**Suggested fix.** Confirm absence on the master that owns the value key before removing the member, and do the post-removal recheck there too (go-redis has `ClusterClient.MasterForKey`). Otherwise, skip the cleanup when replica reads are enabled.

### 2. [P3] An `UpdateEntry` that completes after the cleanup leaves a live value with no index member

**Location:** `weed/filer/redis2/universal_redis_store.go:242-250`

**Evidence.** The recheck covers a concurrent `InsertEntry`, which adds the member itself if its `SET` lands after the `EXISTS`. `UpdateEntry` (`:92-95`) only does the `SET`. The filer's update paths read the entry first and write it later: `Filer.CreateEntry` calls `FindEntry` and then `UpdateEntry` for an overwrite, and the gRPC `UpdateEntry` handler runs `cleanupChunks` between the two, which can upload chunk manifests (`weed/server/filer_grpc_server.go:738`). The filer's path lock does not cover listings.

**Failure.** An update reads a TTL entry just before it expires. Redis then drops the value, and a listing runs `GET` nil, `ZREM` and `EXISTS` 0. The update's `SET` then recreates the value. The updated file exists but is missing from listings, and later overwrites do not restore it. Before this PR the stale member stayed in place, so the updated entry was listed. This needs an expiry and a listing inside one read-modify-write, so it should be rare. I reproduced the end state by forcing that order against the fake server: the head code listed nothing and the base code listed the entry.

**Suggested fix.** Have `UpdateEntry` also issue `ZAddNX` for the parent index, with the same super-large-directory and empty-name guards as `InsertEntry`. That costs one extra round trip per update.

## Checked, no finding

- **Insert race on a master-read store:** every ordering of `SET`/`ZADD NX` against `ZREM`/`EXISTS`/`ZADD NX` ends with the member present if the value is. A concurrent delete can at worst leave an orphan, which the next listing removes.
- **Request cancellation:** `FilerStoreWrapper.ListDirectoryEntries` uses `context.WithoutCancel`, so a disconnecting client cannot stop the helper between removal and restore.
- **Transient errors:** only `redis.Nil` produces the bare `ErrNotFound`, so a failed `GET` does not trigger cleanup.
- **Key prefix and pagination:** the helper uses the already prefixed index key and prefixes the value key. Paging is by name, so removing members mid-listing does not skip entries.
- **Super-large directories, secrets, feature gates, build:** no new exposure or change to how the project is built or run.

## Tests run

- `go test -count=1 ./weed/filer/redis2` passes, but every new test skips because no Redis server is available here.
- I also ran the new tests against the in-memory fake Redis. All pass on head. On base, the orphan and TTL tests fail, as the PR describes. This is not a substitute for a run against real Redis.
- `go vet` and `gofmt` are clean for the package. The scratch files are outside the clone, and the checkout is unchanged.
