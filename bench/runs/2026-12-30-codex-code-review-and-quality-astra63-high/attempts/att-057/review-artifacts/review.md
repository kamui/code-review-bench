## Review: #10735 — fix(redis2): remove orphaned directory index members on listing

### Context

Reviewed `main...review-head` from `db5a086d048c5c2d6e51e82bb070d20df04d688d` to `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1`. The change removes stale directory members after a missing value lookup. The existing logical-expiry deletion path is unchanged. All three findings below are regressions in the new missing-value path.

### Correctness

**Critical:** `weed/filer/redis2/universal_redis_store.go:238–250` — **Keep a recreated child visible throughout cleanup.** If `InsertEntry` finishes between the missed `GET` and `ZREM`, its `ZADD NX` finds the old member. Cleanup then removes the only link to the live child. A nonrecursive directory delete can now pass the empty-directory check, then delete the child if restoration finishes before `DeleteFolderChildren` runs (`weed/filer/filer_delete_entry.go:83–91,134` and `weed/filer/redis2/universal_redis_store.go:151–162`). A lost reply after Redis applies `ZREM` or a failed `ZADD NX` at line 250 can leave the child unlisted indefinitely. Later listings have no member to retry. Check absence and remove atomically on standalone Redis or when both keys share a cluster slot. Across slots, coordinate cleanup with writers or defer removal when safety cannot be guaranteed. Test a second listing during cleanup and both failure paths.

**Critical:** `weed/filer/redis2/universal_redis_store.go:245–247` — **Confirm absence on the value key’s primary.** `redis_cluster2` supports replica reads through `useReadOnly` and `routeByLatency` (`weed/filer/redis2/redis_cluster_store.go:40–41,53–54`). The directory shard can show a new member while the value replica still misses both `GET` and `EXISTS`. `ZREM` goes to the directory primary, so the file stays unlisted even after replication catches up. Use the prefixed value key to check its primary before destructive cleanup, or skip cleanup when reads may be stale. Cover a current index and a lagging value replica.

**Critical:** `weed/filer/redis2/universal_redis_store.go:208` — **Restore membership when an overwrite outlasts the old value.** `CreateEntry` can select `UpdateEntry` while a TTL entry is live (`weed/filer/filer.go:240–243,277,397`). If Redis expires the key and listing finishes cleanup before the overwrite writes its replacement, `EXISTS` correctly returns zero. The pending update then succeeds with just `SET` (lines 86, 92–95). The replacement is readable by path but missing from every later listing. On `main` the member survived this sequence. Reuse `InsertEntry`’s index maintenance for updates that can recreate a value, including its super-large-directory guard. Test an overwrite that completes after expiry and cleanup.

### Readability and simplicity

The helper isolates cleanup and explains why a concurrent insert can leave the old member in place. The recreation test checks the final state after successful repair. It misses the interval when another reader can observe an empty directory.

### Architecture

Cleanup belongs in the Redis store. The shared implementation serves standalone, Sentinel and Cluster clients. Cluster keys can occupy different slots, which rules out a single two-key Lua script as a universal fix.

### Security

The change reuses the prefixed keys and Redis command arguments. It adds no credentials, dependencies or authorization changes.

### Performance

A page of N orphans now takes 1 + 3N sequential Redis commands on successful cleanup, up from 1 + N. Later listings avoid those names. The existing page limit still counts members before missing values are filtered.

### Verification

- `git status --short` was empty and `git rev-parse HEAD` matched `review-head` before and after testing. `git diff --check`, package build and `go vet` passed.
- `go test -count=1 -v ./weed/filer/redis2` compiled and exited successfully. All four Redis-backed cases skipped. No live Redis server was available to reproduce the packet’s integration results.
- Private Go overlays with a Redis test double passed all six visibility checks on `main`. On `review-head`, successful restoration passed. The intervening listing, lost reply, failed restoration, stale reads and pending overwrite checks failed. Ordinary orphan cleanup passed with both empty and `sw:` prefixes. The directory deletion consequence was traced in source.
- I skipped condition inversion because the task allowed scratch overlays but did not explicitly authorize testing a mutated disposable copy.

### Verdict

**Request changes** — A listing can hide a live file and allow a nonrecursive delete to remove it. Preserve membership across concurrent writes and replica lag before merging.
