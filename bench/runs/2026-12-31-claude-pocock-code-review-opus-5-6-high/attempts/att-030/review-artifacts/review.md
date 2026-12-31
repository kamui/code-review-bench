# Review of `main...review-head`: redis2 orphaned directory index members

## Standards

No hard violations and three judgement calls. The documented rules are met: unit tests are included and the PR is small (`.github/pull_request_template.md`), and children are added with `ZAddNX` (`weed/filer/redis/README.md`).

### S1. Failed index restore is silently discarded

- **Where:** `weed/filer/redis2/universal_redis_store.go:250`, also `:238-240`
- **Type:** Judgement call. This is an undocumented convention in the surrounding file, not a baseline smell.
- **Hunk:**
  ```go
  if err := store.Client.ZRem(ctx, dirListKey, fileName).Err(); err != nil {
      return
  }
  ...
  store.Client.ZAddNX(ctx, dirListKey, redis.Z{Score: 0, Member: fileName})
  ```
- **Why it matters:** The only other `ZAddNX` in the file (`InsertEntry`, line 68) checks the error and returns it with context. If this one fails after the `ZRem` succeeded, a live value has no index member. The second commit message describes that state as persistent, because `UpdateEntry` does not re-add the member. Nothing is logged. The file ignores errors on other cleanup calls (lines 166 and 216-217), but those are best-effort deletes, while this is a compensating write.
- **Suggested fix:** Log the `ZAddNX` failure with the path, and optionally the `ZRem` failure too. Failing the listing isn't necessary.

### S2. Possible Data Clumps: three parameters describe one directory child

- **Where:** `weed/filer/redis2/universal_redis_store.go:237`, called at `:208`
- **Type:** Judgement call, minor. Baseline smell: Data Clumps.
- **Hunk:**
  ```go
  func (store *UniversalRedis2Store) removeOrphanedDirectoryListMember(ctx context.Context, dirListKey string, path util.FullPath, fileName string) {
  ```
- **Why it matters:** `dirListKey` and `path` are both derived from the directory and `fileName`, so callers must keep three values consistent. A mismatch would remove a member from one index after checking a different value key. `dirListKey` is already prefixed while `path` is not, and the signature doesn't show that. The test has to rebuild the key by hand.
- **Suggested fix:** Take `(ctx, dirPath util.FullPath, fileName string)` and derive both keys inside. Don't derive `fileName` from `path.DirAndName()`, because that sanitizes the name and might not match the raw stored member.

### S3. New tests have no runner in the repo, so CI always skips them

- **Where:** `weed/filer/redis2/universal_redis_store_test.go:19-21`
- **Type:** Judgement call. This compares against a sibling convention; the PR template's test item is still satisfied.
- **Hunk:**
  ```go
  if os.Getenv("RUN_REDIS_TESTS") != "1" {
      t.Skip("redis2 tests are disabled. Start a redis-server and set RUN_REDIS_TESTS=1 to enable, ...")
  }
  ```
- **Why it matters:** `RUN_REDIS_TESTS` appears only in this file. No workflow, Makefile target or README sets it, so a regression in the cleanup or the race handling would still pass CI. The gate follows `weed/filer/tarantool/tarantool_store_test.go`, but that store also has a `test_tarantool` target in `docker/Makefile` and instructions in its `readme.md`.
- **Suggested fix:** Add a small `test_redis2` target to `docker/Makefile`, or a Redis service in a workflow. Given the "minimum as possible" rule, a follow-up PR is reasonable.

## Spec

The spec used is the PR body plus the second commit's message; there is no originating issue. The core requirement is met: orphans are removed on listing, with and without `keyPrefix`, and the `InsertEntry` race is closed when every Redis call succeeds. Nothing is missing and nothing is out of scope. In three cases a guarantee the spec states does not hold.

### P1. Replica reads can permanently hide live entries in `redis_cluster2`

- **Where:** `weed/filer/redis2/universal_redis_store.go:207-208`, `:237-251`; the options come from `weed/filer/redis2/redis_cluster_store.go:27-28`, `:48-55`
- **Category:** (c) looks implemented, but the implementation looks wrong
- **Spec:** "a member returned by `ZRangeByLex` whose value is absent has had that value deleted or expired — it is never an entry mid-creation."
- **Scenario:** With `routeByLatency` or `useReadOnly` on, go-redis can send `ZRANGEBYLEX`, `GET` and `EXISTS` to replicas, while `ZREM` and `ZADD` go to the master. The index key and the value key are in different slots, so they can replicate at different lag. A freshly inserted entry can show its member while `GET` on a lagging replica returns nil. The code then runs `ZREM` on the master, and the `EXISTS` guard can hit the same stale replica and return 0, so nothing is restored.
- **Evidence:** Reproduced with the real `ClusterClient` (`ReadOnly: true`) against a fake master and replica. After replication caught up, `FindEntry` succeeded on both branches, but the listing was `[]` on head and `[x]` on main.
- **Why it matters:** On main this was a brief omission that healed itself. On head the loss persists and affects any entry, not only TTL ones. A later `CreateEntry` finds the value and takes the update path in `weed/filer/filer.go`, which never re-adds the member. A recursive delete also misses the entry. Both options default to off, so default deployments are unaffected; with them on, ordinary lag plus list-after-write is enough.
- **Suggested fix:** Confirm absence on the master before `ZREM`, and run the post-removal check there too (`ClusterClient.MasterForKey`). Alternatively, skip the cleanup when replica reads are enabled.

### P2. An in-flight `UpdateEntry` still loses its member

- **Where:** `weed/filer/redis2/universal_redis_store.go:242-248`, with `:92-95`
- **Category:** (c) looks implemented, but the implementation looks wrong
- **Spec:** "UpdateEntry does not re-add it, so the loss persisted. Restore the member when the value is present again after the removal."
- **Scenario:**
  1. `CreateEntry` or gRPC `UpdateEntry` calls `FindEntry` and sees the old TTL entry.
  2. Redis expires the value.
  3. A concurrent listing gets nil, runs `ZREM`, and `EXISTS` returns 0.
  4. The writer's `Store.UpdateEntry` issues its `SET`, with no `ZADD`.

  The guard only helps if the `SET` lands before `EXISTS`. `InsertEntry` is safe because its own `ZADD` follows.
- **Evidence:** Reproduced in this order against an in-process fake, with the update clearing the TTL. On head the entry is findable but the listing is `[]`; on main it is `[x]`.
- **Why it matters:** This is a regression that leaves a live entry hidden from listings, and later overwrites also go through `UpdateEntry`, so they do not repair it. Likelihood is low: the write must straddle the expiry with a listing in between, and it matters mainly when the update clears or lengthens the TTL.
- **Suggested fix:** Have `UpdateEntry` also run `ZAddNX` after its `SET`, outside super-large directories. Every value write would then be followed by an index add, at the cost of one extra round trip per update.

### P3. A failed restore is silent and is not retried

- **Where:** `weed/filer/redis2/universal_redis_store.go:250`, also `:238-240`
- **Category:** (c) looks implemented, but the implementation looks wrong
- **Spec:** "The `ZREM` result is discarded, matching the adjacent expiry branch: a failed repair is retried on the next listing and must not fail the listing itself."
- **Scenario:** This was true of the one-line version. The second commit added a step that must succeed after the removal. If an insert races the cleanup and the restoring `ZAddNX` fails, or the filer dies between the two calls, the member is gone. The next listing never visits that name, so nothing retries. The early return on a `ZREM` error has the same gap if Redis applied the command but the reply was lost.
- **Evidence:** With an injected `ZADD` error after a racing insert, head leaves the entry findable but unlisted.
- **Why it matters:** The result is again a persistently hidden live entry, with no log line. Likelihood is very low, since it needs both the race and a failure that outlasts go-redis's default retries.
- **Suggested fix:** Log the restore failure with the path. On a `ZREM` error, still run the check and restore. The `UpdateEntry` change in P2 would also let a later overwrite repair the entry.

**What was run:** `go test -count=1 -v ./weed/filer/redis2` passes, but every live-Redis case skips. `go vet` and `gofmt` on the package are clean. Against an in-process fake Redis, the three original cases fail on main and all the PR's tests pass on head. Behaviour on a real Redis server or cluster and `go build ./weed/...` were not verified.

## Summary

**Standards:** 3 findings, 0 hard violations; the worst is the silently discarded index restore (S1). **Spec:** 3 findings; the worst is replica reads permanently hiding live entries in `redis_cluster2` (P1).
