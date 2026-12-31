# Code review: `main...review-head` (PR #10735)

Fixed point `main` (`db5a086d0`), head `6c8fde664`, 2 commits, 2 files. Spec source: the PR body and the follow-up commit message (there is no originating issue). Standards source: `.github/pull_request_template.md`, plus the smell baseline. No Redis server was available, so the live-Redis tests did not run against a real server.

## Standards

**Documented-standard violations: none.** The diff includes unit tests and stays small. The template's other items (description, wiki changes, review sign-offs) can't be judged from a diff.

The smells below are all judgement calls.

#### S1. Possible Duplicated Code: two ways to clean up a stale index member (low)
`weed/filer/redis2/universal_redis_store.go:216-217` (existing) and `:237-250` (new).
The expiry branch does `Del` then `ZRem(ctx, dirListKey, fileName)`. The new not-found branch calls `removeOrphanedDirectoryListMember`, which does the `ZRem` and then re-checks for a concurrent insert.
**Why it matters:** the two paths remove the same kind of member with different protection against a concurrent insert.
**Fix:** have the expiry branch call the helper after its `Del`.

#### S2. Possible Duplicated Code: adding an index member (low)
`weed/filer/redis2/universal_redis_store.go:68` and `:250`.
`ZAddNX(..., redis.Z{Score: 0, Member: name})` now appears twice.
**Why it matters:** a change to how members are stored has to be made in both places.
**Fix:** extract a small `addDirectoryListMember(ctx, dirListKey, name)` that returns the command's error.

#### S3. Possible Data Clumps: the helper's parameters (low)
`weed/filer/redis2/universal_redis_store.go:237`.
`(dirListKey string, path util.FullPath, fileName string)` describes one child entry three ways, and `path` already determines the other two.
**Why it matters:** a caller can pass values that don't match each other.
**Fix:** pass only `path` and derive the rest with `DirAndName()`. Keeping it as is is also reasonable, since it avoids rebuilding the key inside the listing loop.

#### S4. Possible Duplicated Code: test assertions (low)
`weed/filer/redis2/universal_redis_store_test.go:88-141`.
`len(x) != 1 || x[0] != "..."` followed by `t.Fatalf` is repeated for both listed names and index members.
**Why it matters:** the same comparison is maintained in several places.
**Fix:** use `slices.Equal`, or a small `assertNames` helper.

Two observations the Standards reviewer made outside its axis:

#### N1. Ignored errors (note)
`weed/filer/redis2/universal_redis_store.go:237-250`.
`removeOrphanedDirectoryListMember` drops the errors from `ZRem` and `ZAddNX` without logging.
**Why it matters:** if `ZAddNX` fails after a successful `ZRem`, a live entry can disappear from listings with no trace.
**Fix:** log that error.

#### N2. Tests skipped by default (note)
`weed/filer/redis2/universal_redis_store_test.go:20-22`.
The new tests only run with `RUN_REDIS_TESTS=1`, and no workflow under `.github/` sets it.
**Why it matters:** CI appears not to exercise them.

## Spec

**(a) Missing or partial requirements:** none. The not-found-branch `ZREM`, the follow-up restore and the described tests (with `keyPrefix` empty and set) are all there.

**(b) Scope creep:** none. The helper and its third test are covered by the follow-up commit message.

**(c) Implemented, but wrong:**

#### P1. Cluster replica reads can permanently remove a live member (high)
`weed/filer/redis2/universal_redis_store.go:207-208` and `:238-250`. High confidence from the code and go-redis routing; not reproduced on a real cluster.
**Spec:** "a member returned by `ZRangeByLex` whose value is absent has had that value deleted or expired — it is never an entry mid-creation."
**Why it matters:** this fails on `redis_cluster2` with `routeByLatency=true` or `useReadOnly=true`, where `ZRANGEBYLEX`, `GET` and `EXISTS` can all be served by replicas while `ZREM` goes to the master.
1. `InsertEntry` completes its `SET` and `ZADD` on the masters. The index key and value key can be on different shards.
2. The index shard's replica has caught up, but the value shard's replica is still lagging.
3. A listing sees the member, `GET` returns nil, and `ZREM` removes it on the master.
4. `EXISTS` hits the same lagging replica and returns 0, so nothing is restored.

The file exists but stays out of listings until another `InsertEntry` on that path. Before this change, the omission lasted only as long as the lag.
**Fix:** confirm absence on the value key's master, both before `ZREM` and in the recheck (e.g. `ClusterClient.MasterForKey`), or skip cleanup when replica reads are enabled. Add a test for whichever you choose.

#### P2. Cancelling a listing between `ZREM` and the restore loses a live member (medium-high)
`weed/filer/redis2/universal_redis_store.go:238-250`. Reproduced by the reviewer against an in-memory fake Redis, not a real server.
**Spec:** "Restore the member when the value is present again after the removal", and "a failed repair is retried on the next listing".
**Why it matters:** a listing gets not-found, a concurrent `InsertEntry` recreates the file, `ZREM` runs, and then the client disconnects or the deadline passes. `EXISTS` and `ZAddNX` both use the cancelled `ctx`, so both fail. In the probe, the index held `[f]` without cancellation and `[]` with cancellation after `ZREM`, and no error was returned.

The same loss happens if `ZREM` is applied but its reply is lost (line 239 returns early), if `ZAddNX` fails (its error is ignored), or if the filer dies between the calls. A failed restore is never retried, because listings only visit existing members. The spec's retry claim holds for a failed `ZREM`, not a failed restore.
**Fix:** run the removal and restore on `context.WithoutCancel(ctx)` with a short timeout. Don't return early on a `ZREM` error; still check and restore. Log restore failures. A process crash would still need a separate repair path.

#### P3. A concurrent `UpdateEntry` can recreate a value with no member (low)
`weed/filer/redis2/universal_redis_store.go:207-208`. High confidence in the interleaving, but the window is narrow.
**Spec:** "A member cannot legitimately outlive a missing value."
**Why it matters:** `CreateEntry` overwriting an existing TTL file finds the old entry. The key then expires or is evicted, and a listing removes the member. `UpdateEntry` then does `SET` only, leaving a live file that isn't listed. Before this change the member survived, so the file reappeared.
**Fix:** have `UpdateEntry` also `ZAddNX` the member (skipping super-large directories).

#### P4. The tests don't exercise the race they are there to guard (low)
`weed/filer/redis2/universal_redis_store_test.go:106-121`. High confidence.
**Spec:** "keep the index member when a concurrent insert recreates the value".
**Why it matters:**
- `TestRemoveOrphanedDirectoryListMemberKeepsRecreatedEntry` calls the helper on a value that already exists. There is no interleaving, and it would pass if the helper did nothing.
- It runs only with an empty `keyPrefix`, so dropping `getKey` from the `EXISTS` call at line 245 would go undetected.
- All these tests skip without `RUN_REDIS_TESTS=1`. In the reviewer's run all of them skipped, so none of their assertions were checked.

**Fix:** inject the insert and a cancellation through a go-redis hook around `ZREM`, and run it with a prefix too.

**Checked, no problem found:** without failures or replica lag, the restore handles each ordering of a concurrent `InsertEntry`'s `SET`/`ZADD` against `ZREM`/`EXISTS`. `keyPrefix` is applied correctly, standalone and sentinel read from the master, super-large directories are unaffected, and transient `GET` errors don't trigger cleanup.

#### N3. Outside this diff: the expiry branch has a similar race (note, pre-existing)
`weed/filer/redis2/universal_redis_store.go:214-220`.
The logical-expiry branch's unconditional `DEL` and `ZREM` can remove a freshly re-inserted entry.

---

**Summary:** Standards: 4 findings, all judgement-call smells, plus 2 notes; worst is S1 (the two cleanup paths protect against concurrent inserts differently). Spec: 4 findings, plus 1 pre-existing note; worst is P1 (with cluster replica reads enabled, a live file can be permanently hidden from listings).
