# Thermo-nuclear review: seaweedfs/seaweedfs#10735

Range `db5a086d0..6c8fde664`: `weed/filer/redis2/universal_redis_store.go` (+17) and its new test file.

There is one actionable finding. On a single Redis primary the cleanup and its re-add handle the concurrent-insert race correctly. With cluster replica reads enabled, the same code can permanently remove live entries from directory listings.

## Findings

### 1. [High / P1] A lagging replica makes listing permanently delete the index member of a live file

**Where:** `weed/filer/redis2/universal_redis_store.go:237-251` (`removeOrphanedDirectoryListMember`), called from line 208. It affects `redis_cluster2` when `routeByLatency = true` (offered in `weed/command/scaffold/filer.toml`) or `useReadOnly = true`.

**Evidence:**
- `redis_cluster_store.go:53-54` passes these options into `redis.ClusterOptions`. In go-redis v9.21.0, `RouteByLatency` switches `ReadOnly` on (`osscluster.go:205-206`), and read-only commands then go to `slotReadOnlyNode` rather than the master (`cmdNode`, `osscluster.go:2389-2405`). With `useReadOnly` that is a replica. With `routeByLatency` it is the closest node, which may be a replica.
- So `GET` in `FindEntry` can return `redis.Nil` only because the replica has not yet received the `SET`. The new branch treats that as proof the value is gone and sends `ZREM` to the master.
- The safeguard added in the second commit does not help. `EXISTS` is also a read-only command, so it goes to the same lagging replica, returns 0, and the function returns without re-adding the member.
- The index key and the value key hash to different slots, as the second commit message notes, so they can sit on shards that replicate at different speeds. A listing can therefore see a new member in the index while the value is still missing from the other shard's replica.

**Reproduced:** I ran the real `RedisCluster2Store` with `useReadOnly` against a small in-process fake cluster (one master, one replica), using a test overlay kept outside the clone. No real Redis server was available. The replica had the index entry but not yet the value.

| | Commands the master received | First listing | Listing after the replica caught up |
| --- | --- | --- | --- |
| Base `db5a086d0` | `SET ZADD` | 0 entries | 1 entry |
| Head `6c8fde664` | `SET ZADD ZREM` | 0 entries | **0 entries**, although the value is still on the master |

**What breaks:**
- Before this change, replica lag hid a file from one listing. Now it hides it for good. `UpdateEntry` does not re-add the member, so only another `InsertEntry` on the same path brings it back.
- Listing a directory while files are being written to it can hit this. A replica that serves stale data after losing its master link widens the window from milliseconds to the whole outage, for every member it cannot resolve.
- The file disappears from `ls` and S3 listings while still being readable by its exact path. If it is a subdirectory, its whole subtree drops out of traversal.
- Recursive delete works from the same index, so the hidden file's value key and chunks are left behind.
- `volume.fsck` builds its set of referenced chunks from listings (`command_volume_fsck.go:300`, then `TraverseBfs`, then `ListEntries`). It would report the hidden file's chunks as orphans, and `-reallyDeleteFromVolume` could delete live data.

**Direction for a fix:** decide that a value is absent only from the slot master, for both the check before `ZREM` and the re-check after it (for example through `ClusterClient.MasterForKey`). A simpler option is to skip the cleanup when the cluster client has replica reads enabled.

## Checked, with nothing to report

- **Single-primary interleavings with `InsertEntry`:** wherever the `SET` falls relative to `GET`, `ZREM` and `EXISTS`, either the re-add or the insert's own `ZADD` restores the member. Standalone and sentinel clients read from the master.
- **Narrow failure windows in the re-add:** a lost `ZREM` reply, a failed `ZADD` or a crash between the two calls would matter only if the same path were re-inserted in that exact gap. I did not rate these as findings.
- **Cancellation between `ZREM` and `ZADD`:** `FilerStoreWrapper.ListDirectoryEntries` detaches the context with `context.WithoutCancel`, so a client disconnect cannot interrupt the pair.
- **Key prefix, super-large directories, error matching:** the same prefixed keys are used as elsewhere. Super-large directories have no index to iterate. Only the bare `ErrNotFound` sentinel reaches the cleanup.
- **Security, feature gates, developer workflow:** no issues. The new live-Redis tests skip unless `RUN_REDIS_TESTS=1`.

## Test status

`go test -count=1 ./weed/filer/redis2` passes at head, but every test in the new file skips because there is no Redis server, so none of them ran here. None of them configures a cluster or replica reads. The clone was left unchanged.
