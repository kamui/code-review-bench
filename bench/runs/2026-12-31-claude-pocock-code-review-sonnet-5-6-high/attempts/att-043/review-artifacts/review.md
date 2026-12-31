# Code review: `main...review-head` (PR #10735)

Fixed point `main` (`db5a086d0`), head `6c8fde664`, 2 commits, 2 files, +160. There is no originating issue, so the pull-request description is the spec.

## Standards

**Hard violations: none.** The only standards source is `.github/pull_request_template.md`. Its testing item ("I have added unit tests if possible") is met by the new test file. Its other items concern the description and author attestations, which the diff can't show.

**S1. Possible Duplicated Code (judgement call, minor):** `weed/filer/redis2/universal_redis_store_test.go:95` (also lines 99, 114 and 118)

The same "exactly one element with this name" check appears four times:

```go
if names := listNames(t, store, dir); len(names) != 1 || names[0] != "alive" {
...
if members := indexMembers(t, store, dir); len(members) != 1 || members[0] != "alive" {
```

- **Why it matters:** The compound condition obscures the intent, and each copy has to repeat the expected name in both the condition and the message.
- **Fix:** Use `slices.Equal(names, []string{"alive"})`, or a small `assertNames(t, got, want...)` helper, which would also cover the empty-list checks at lines 136 and 140.

**S2. Possible Data Clumps (judgement call, minor):** `weed/filer/redis2/universal_redis_store.go:237` (call site at line 208)

The signature passes three related values:

```go
func (store *UniversalRedis2Store) removeOrphanedDirectoryListMember(ctx context.Context, dirListKey string, path util.FullPath, fileName string)
```

- **Why it matters:** `path` is built from the directory and `fileName`, and `dirListKey` comes from the same directory. A caller could pass values that don't match; the test at lines 109–112 assembles all three by hand.
- **Fix:** Pass `(ctx, dirPath, fileName)` and derive both inside. This rebuilds the key and path on a rarely taken path, so keeping the current signature is also reasonable.

## Spec

**(a) Missing or partial requirements:** none found. The `ZREM` is in the not-found branch and reuses the prefixed `dirListKey`. The described tests exist, run with and without `keyPrefix` where claimed, and are gated on `RUN_REDIS_TESTS`.

**(b) Behaviour not asked for:**

**B1. Low (description is stale):** `weed/filer/redis2/universal_redis_store.go:237` (237–251)

- **Spec:** "One line: `ZREM` the member in the not-found branch, mirroring what the expiry branch already does".
- **Diff:** it adds a helper that does `ZREM`, then `EXISTS`, then possibly `ZAddNX`, plus a test the description doesn't list (`TestRemoveOrphanedDirectoryListMemberKeepsRecreatedEntry`).
- **Why it matters:** The description no longer matches the diff: it promises a one-line `ZREM`, and the commit 6c8fde664 race handling and its test are not described. The extra logic fixes a real race with `InsertEntry`, so keep it.
- **Fix:** Update the description, including "A member cannot legitimately outlive a missing value" and "all three cases".

**(c) Implemented but wrong:**

**C1. High: replica reads can permanently unlist a live file on `redis_cluster2`.** `weed/filer/redis2/universal_redis_store.go:245` (also 208, 238)

- **Spec:** "a member returned by `ZRangeByLex` whose value is absent has had that value deleted or expired — it is never an entry mid-creation."
- **Why that is false:** with `routeByLatency = true` (which forces `ReadOnly`) or `useReadOnly = true`, `ZRANGEBYLEX`, `GET` and `EXISTS` can all go to replicas (go-redis `osscluster.go:205-206`, `2399-2405`). The index key and value key can sit on different shards with independent replication lag. Both options default to `false`.
- **Scenario:**
  1. `InsertEntry` writes the value on shard A's master and the member on shard B's master.
  2. Shard B's replica has the member, but shard A's replica doesn't have the value yet.
  3. The listing's `GET` returns nil, so `ZREM` removes the member on B's master.
  4. `EXISTS` hits the lagging replica, returns 0, and the member is not restored.
- **Why it matters:** The file exists but stays out of listings until another `InsertEntry` on that path. `UpdateEntry` won't repair it. `DeleteFolderChildren` also misses it, leaving the value behind. Before this change the entry reappeared once the replica caught up.
- **Fix:** Confirm absence on the value key's master before removing, and recheck there too (e.g. `ClusterClient.MasterForKey(ctx, key)` then `Exists`).

**C2. Low: removing an orphaned subdirectory member can leak its child index.** `weed/filer/redis2/universal_redis_store.go:238`

- **Spec:** the same orphan comes from "an out-of-band `DEL`, `maxmemory` eviction".
- **Scenario:**
  1. Directory `/p/d` loses its value key this way, but `/p/d\x00` still lists its files.
  2. Listing `/p` now removes `d` from the parent index, including the listing done during a recursive delete of `/p`.
  3. `DeleteFolderChildren(/p)` only walks members, so it never deletes `/p/d\x00`. Before this change it did.
- **Why it matters:** Recreating the directory makes files that a recursive delete should have hidden show up again, since their values were never removed.
- **Fix:** Keep the member if `<path>\x00` still exists, or clean up that subtree explicitly.

**C3. Low: a failed restore is not retried.** `weed/filer/redis2/universal_redis_store.go:250` (238–250)

- **Spec:** "a failed repair is retried on the next listing and must not fail the listing itself."
- **Why that is false for the restore:** Once `ZREM` succeeds, a later listing no longer sees the member, so a live entry whose restore fails stays unlisted, and nothing is logged.
- **Scenario:** a concurrent insert recreates the value, then the `ZAddNX` fails, the listing's context is cancelled, or the filer dies between the calls. The same applies if `ZREM` runs on the server but returns a timeout, because the helper returns early.
- **Fix:** At least log the `ZAddNX` error, and don't return early on an ambiguous `ZREM` error. Closing the gap fully isn't possible with two keys that may be on different cluster slots, so the description should say so.

**Claims that hold up:**
- **Transient errors:** only `redis.Nil` produces the bare `ErrNotFound`, so other errors don't trigger removal.
- **`keyPrefix`:** both the index key and the value key are prefixed correctly.
- **Super-large directories:** they get no index members, so the new path isn't reached.
- **Concurrent `InsertEntry` with master reads:** the restore covers the interleavings traced.

## Verification

`go test -count=1 -v ./weed/filer/redis2` builds and exits 0, but every test **skips** because no Redis server is available. The description's "fail on master, pass with the change" results are therefore unverified, and C1–C3 come from reading the code, not from reproducing them.

## Summary

Standards: 2 findings (0 hard violations, 2 judgement calls), worst is S1, the repeated test assertion. Spec: 4 findings, worst is C1, where replica reads on `redis_cluster2` can permanently unlist a live file.
