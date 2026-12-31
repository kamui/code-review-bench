Review of `main...review-head` (`db5a086d0..6c8fde664`): 2 commits, 2 files.

## Standards

The only documented standard is `.github/pull_request_template.md`. The diff has **no hard violations** of it: tests were added, and the production change is 17 lines. The two items below are baseline code smells.

**S1. Possible Duplicated Code: two removal rules** (judgement call, low). `weed/filer/redis2/universal_redis_store.go:216-217`, compared with `:237-250`

The new orphan path removes the member, re-checks the value key and restores the member. The expiry path, which predates this change, still does a bare removal:

```go
store.Client.Del(ctx, store.getKey(string(path))).Result()
store.Client.ZRem(ctx, dirListKey, fileName).Result()
```

The second commit's reasoning (a concurrent `InsertEntry` whose `ZAddNX` was a no-op) applies to the expiry removal too, and a reader can't tell why only one path guards against it. Keep the `Del` and replace the `ZRem` with `store.removeOrphanedDirectoryListMember(ctx, dirListKey, path, fileName)`, so both paths share one removal rule. This would not stop the `Del` itself from deleting a freshly written value, which is a separate, older race.

**S2. Possible Duplicated Code: repeated test assertions** (judgement call, low). `weed/filer/redis2/universal_redis_store_test.go:95-101, 114-120, 136-142`

The same length-and-element check followed by a hand-written `t.Fatalf` repeats. It is only noise, with no behavioural risk. Use `assert.Equal(t, []string{"alive"}, names)` and its equivalents; `testify` is already used under `weed/filer`.

The Standards reader also raised replica reads and the failed restore. Those are correctness points rather than standards items, and the Spec axis reports them as P1 and P3.

## Spec

The spec is the pull-request description plus the commit messages; there is no originating issue.

- **Missing or partial requirements:** none. The `ZREM` uses the already-prefixed key, the restore step and the described tests exist, and `redis3` is untouched.
- **Scope creep:** none. The restore step comes from the second commit, though the description still says "One line: `ZREM` the member".
- **Implemented but wrong:** the three items below.

**P1. Replica reads in `redis_cluster2` can permanently hide a live file** (high; opt-in configuration). `weed/filer/redis2/universal_redis_store.go:245-248`, with `:207-208`

> "A member cannot legitimately outlive a missing value"
>
> "Restore the member when the value is present again after the removal."

With `useReadOnly` or `routeByLatency` on (`redis_cluster_store.go:53-54`), `ZRangeByLex`, `GET` and `EXISTS` can be served by replicas, while `ZREM` and `ZADD` go to the master.

1. `InsertEntry` writes the value and the member. They are in different slots and replicate independently.
2. A listing sees the member on an up-to-date replica, but `GET` on a lagging one returns nil.
3. `ZREM` removes the member on the master.
4. `EXISTS` hits a lagging replica, returns 0, and nothing is restored.

A file that exists can lose its index member and then never appear in listings. Before this change it was only skipped until the replica caught up. The entry stays unlisted until another `InsertEntry` on that path.

Run the confirming `EXISTS` against the master (for `*redis.ClusterClient`, `MasterForKey(ctx, valueKey)`) and restore based on that answer.

The `filer.toml` scaffold names the first option `readOnly`, but the code reads `useReadOnly`. `routeByLatency` matches, so the documented config can reach this.

**P2. `UpdateEntry` can still recreate a value with no index member** (low to medium). `weed/filer/redis2/universal_redis_store.go:92-95`, with `:245-248`

> "`UpdateEntry` does not re-add it, so the loss persisted."

The restore only covers a value written before the `EXISTS`:

1. The filer reads an existing entry ahead of an update.
2. Its value key disappears (eviction, out-of-band `DEL` or TTL expiry).
3. A listing runs: `GET` is nil, then `ZREM`, then `EXISTS` returns 0.
4. `UpdateEntry` `SET`s the value and never `ZADD`s it.

The entry is readable by path but missing from listings, and `DeleteFolderChildren` will not delete it. Before this change the old member stayed, so the rewritten value was listed again. The window is narrow, and a rewritten plain TTL entry that keeps its old `Crtime` past the deadline is logically expired anyway.

Have `UpdateEntry` also `ZAddNX` the name, with the same super-large-directory and empty-name guards as `InsertEntry` (for example by delegating to it).

**P3. A failed restore is never retried** (low). `weed/filer/redis2/universal_redis_store.go:238-240, 250`

> "a failed repair is retried on the next listing and must not fail the listing itself."

That holds only for a `ZREM` that was never applied. Once the member is removed, no later listing can see it, so a failed restore is permanent until another `InsertEntry` on that path. If a concurrent insert has recreated the value, any of these loses it:

- `ZAddNX` fails (timeout or failover). The error is discarded and not logged.
- `ZREM` is applied but its reply is lost, so the function returns before checking the value.
- The process stops between the calls.

Run the existence check even when `ZREM` returns an error, and retry or at least log a failed `ZAddNX`. A process crash between the calls stays possible without atomicity. Request cancellation is not a concern on the normal filer path, because `FilerStoreWrapper.ListDirectoryEntries` uses `context.WithoutCancel`.

**Also noted, not counted as findings:**

- The restore test calls the helper directly on a live value and does not drive the race through a listing. Nothing covers replica reads or `UpdateEntry`.
- Older behaviour: orphans still use up `limit` slots on the listing that removes them, so that page can come back short and report no more entries when there are some. The change limits this to once per orphan.

**Verification:** `go test -count=1 -v ./weed/filer/redis2` passed, but every test case was skipped because no Redis server is available. Nothing in the repository outside this package sets `RUN_REDIS_TESTS`. The findings come from reading the code, including go-redis v9.21.0 routing for P1, and none was reproduced at runtime.

**Summary:** Standards: 2 findings, both low-severity judgement calls; the more substantive is S1 (two different removal rules). Spec: 3 findings; the worst is P1 (replica reads can permanently hide a live file).
