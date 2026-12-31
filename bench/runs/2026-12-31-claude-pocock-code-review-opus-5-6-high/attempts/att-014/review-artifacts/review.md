# Code review: `main...review-head`

## Standards

**No hard violations.** The only documented standard is `.github/pull_request_template.md`. The diff adds tests, and it is one focused fix with 17 added lines of production code. All three findings below are judgement calls.

- **`weed/filer/redis2/universal_redis_store.go:250`: judgement call, package error-handling convention (undocumented, not a baseline smell)**
  ```go
  store.Client.ZAddNX(ctx, dirListKey, redis.Z{Score: 0, Member: fileName})
  ```
  - **Why it matters:** The error from this restore step is silently dropped, as is the `ZRem` error at 238-240. Discarding errors on a cleanup removal matches neighbouring code (lines 166 and 216-217), and a failed removal is simply retried on the next listing. The `ZAddNX` is different: if it fails after the `ZRem` succeeded, a live value has no index member. That is the persistent loss commit 6c8fde664 says it prevents. The only other `ZAddNX` in this file (`InsertEntry`, line 68) checks and wraps its error.
  - **Fix:** At minimum, log it with the path: `if err := ...ZAddNX(...).Err(); err != nil { glog.ErrorfCtx(ctx, "restore %s in dir list: %v", path, err) }`.

- **`weed/filer/redis2/universal_redis_store.go:208` and `:216-217`: judgement call, possible Duplicated Code**
  ```go
  store.removeOrphanedDirectoryListMember(ctx, dirListKey, path, fileName)   // new, race-guarded
  ...
  store.Client.Del(ctx, store.getKey(string(path))).Result()                 // existing, unguarded
  store.Client.ZRem(ctx, dirListKey, fileName).Result()
  ```
  - **Why it matters:** The same loop now removes a stale index member in two ways, and only the new one handles a concurrent insert. A reader can't tell whether the difference is intentional. The second site predates this diff, and the "minimum as possible" rule is a fair reason to defer it.
  - **Fix:** Have the logical-expiry branch call the helper after its `Del`, or add a short comment saying why it doesn't. Reusing the helper would not stop the `Del` itself from deleting a freshly inserted value.

- **`weed/filer/redis2/universal_redis_store.go:237`: judgement call (minor), possible Data Clumps / redundant parameters**
  ```go
  func (store *UniversalRedis2Store) removeOrphanedDirectoryListMember(ctx context.Context, dirListKey string, path util.FullPath, fileName string)
  ```
  - **Why it matters:** `dirListKey` and `fileName` can both be derived from `path`, so callers can pass values that don't match. The test has to rebuild all three by hand (`universal_redis_store_test.go:109`). `InsertEntry` and `DeleteEntry` in the same file derive them with `DirAndName()`.
  - **Fix:** Take only `(ctx, path)` and derive the rest inside with `dir, name := path.DirAndName()`. Keeping the parameters to avoid recomputing in the loop is also defensible.

Checked, not a finding: the env-gated tests (`RUN_REDIS_TESTS=1`) follow the existing pattern in `weed/filer/tarantool/tarantool_store_test.go:16`. No workflow under `.github/workflows` mentions redis, so these tests are skipped in CI, and a green run says nothing about this change.

## Spec

Spec source: the pull-request description and commit messages (there is no originating issue).

The main path does what the spec asks: orphans are removed on listing, and a concurrent `InsertEntry` is handled. The reviewer ran the real store code through an in-memory go-redis hook, on both `main` and head. The package builds, but every PR test skipped because no Redis was available, so the PR's live-Redis results are unconfirmed.

### (a) Missing or partial requirements

None.

### (b) Scope creep

None. The helper, `EXISTS` and `ZADD NX` go beyond the description's "One line: `ZREM` the member in the not-found branch", but commit 6c8fde664 explicitly asks for them. The description was not updated for that commit: it still says "One line" and does not mention the fourth test case.

### (c) Implemented, but looks wrong

- **`weed/filer/redis2/universal_redis_store.go:237-251` (called at `:208`; `UpdateEntry` at `:92-95`): an `UpdateEntry` that lands after the cleanup leaves a live entry permanently unlisted (regression against `main`)**
  - **Spec lines:** "`UpdateEntry` does not re-add it, so the loss persisted." and "Restore the member when the value is present again after the removal."
  - **Scenario:**
    1. A writer reads an existing entry, as `Filer.CreateEntry` does at `weed/filer/filer.go:242`.
    2. Redis expires or evicts the value key.
    3. A listing runs `GET` → nil, `ZREM`, `EXISTS` → 0, and returns.
    4. The writer still holds the old entry, so it takes the update path (`filer.go:277`). `UpdateEntry` only does `SET`, so nothing re-adds the member.
  - **Evidence:** Reproduced with the in-memory hook. On head, `FindEntry` succeeds but listings return `[]` every time; the same sequence on `main` returns `[a]`. The restore only helps if the update's `SET` lands before the `EXISTS`.
  - **Why it matters:** The loss does not heal. Later overwrites find the entry and go through `UpdateEntry` again, so it takes a delete and recreate to fix. `DeleteFolderChildren` also walks the index, so deleting the parent directory leaves the value behind. An ordinary TTL entry updated with the same `TtlSec` keeps its old `Crtime` and is logically expired anyway. The harm falls on updates that clear or extend the TTL, S3-expiry entries (whose expiry uses `Mtime`), and evicted non-TTL entries.
  - **Fix:** Make `UpdateEntry` run the same `ZADD NX` as `InsertEntry`, respecting super-large directories; the simplest form is to delegate to `InsertEntry`. It costs one extra command per update. Add a test for this ordering.
  - **Confidence:** High on the behaviour. The window is narrow, but it is the same kind of race the second commit set out to close.

- **`weed/filer/redis2/universal_redis_store.go:245-248` (and `:203-208`): with replica reads enabled, replication lag can remove a live entry from the index**
  - **Spec lines:** "**A member cannot legitimately outlive a missing value.**" and "Restore the member when the value is present again after the removal."
  - **Scenario:** `[redis_cluster2]` supports `routeByLatency` and `useReadOnly` (`redis_cluster_store.go:49-50`), and go-redis then sends `GET`, `EXISTS` and `ZRANGEBYLEX` to replicas. The value and index keys are generally in different slots, so a listing can see a new member while the value's replica still lags. `GET` returns nil, `ZREM` goes to the master, and `EXISTS` can hit the same lagging replica and return 0. The member of a fully inserted entry is then deleted.
  - **Evidence:** Simulating a stale value replica gives `FindEntry` OK and later listings `[]` on head, against `[a]` on `main`. The routing was confirmed in the go-redis source, not on a real cluster.
  - **Why it matters:** `main` skipped the entry only while the replica lagged. Head loses it from every later listing.
  - **Fix:** Confirm absence on the master before removing, for example with `MasterForKey` on the cluster client. Otherwise, skip the cleanup when replica reads are enabled.
  - **Confidence:** High on the logic, medium on real-world frequency. Both options default to off. The scaffold documents `readOnly` but the code reads `useReadOnly`, so `routeByLatency` is the likely trigger.

- **`weed/filer/redis2/universal_redis_store.go:238-250`: a failed restore is silent and never retried (low severity)**
  - **Spec line:** "a failed repair is retried on the next listing and must not fail the listing itself."
  - **Scenario:** That holds for a failed `ZREM`, but not for the restore added in the second commit. If a concurrent insert's `ZADD NX` was a no-op, `ZREM` succeeds, and then the restoring `ZADD NX` fails (connection loss or failover), the member is already gone. The next listing never sees it, so nothing retries. The early return at `:238-240` has the same gap if `ZREM` was applied but its reply was lost.
  - **Evidence:** Reproduced with injected errors on `EXISTS` and `ZADD`: `FindEntry` OK, later listings `[]`. Request cancellation is not a trigger, because `FilerStoreWrapper` uses `context.WithoutCancel`.
  - **Why it matters:** A live entry disappears from listings with nothing in the log about the failed restore.
  - **Fix:** At minimum, log a `ZADD NX` failure with the path, and attempt the restore check when `ZREM` errors. Re-adding the member in `UpdateEntry` (first finding) would also let later writes repair it.
  - **Confidence:** High on the behaviour. It needs both the insert race and a Redis failure, so it will be rare.

## Summary

Standards: 3 findings, all judgement calls; worst is the discarded `ZAddNX` error at line 250. Spec: 3 findings; worst is that an `UpdateEntry` landing after the cleanup leaves a live entry permanently unlisted.
