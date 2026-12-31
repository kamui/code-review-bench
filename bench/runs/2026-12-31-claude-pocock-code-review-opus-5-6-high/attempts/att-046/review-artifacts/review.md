# Code review: `main...review-head` (seaweedfs/seaweedfs#10735)

## Standards

No hard violations of a documented standard. Everything below is a judgement call from reading the code.

**1. A failed restore is silently dropped**

`weed/filer/redis2/universal_redis_store.go:237-251` (judgement call; neighbouring convention, not a documented standard)

```go
store.Client.ZAddNX(ctx, dirListKey, redis.Z{Score: 0, Member: fileName})
```

Why it matters: This call prevents the loss that commit 6c8fde664 describes: a live value with no index member, which `UpdateEntry` does not re-add. If it fails after the `ZRem` succeeded (cancelled `ctx`, dropped connection), that state returns with no log or error. `InsertEntry` (line 68) checks and wraps the error from the same `ZAddNX`. The logical-expiry branch (lines 216-217) ignores its errors, but those are pure cleanup and get retried on the next listing; a failed restore is not.

Suggested fix: Log the `ZAddNX` error with `glog`, including the path.

**2. Possible Data Clumps / redundant parameters**

`weed/filer/redis2/universal_redis_store.go:237` (judgement call, minor)

```go
func (store *UniversalRedis2Store) removeOrphanedDirectoryListMember(ctx context.Context, dirListKey string, path util.FullPath, fileName string)
```

Why it matters: `dirListKey` and `fileName` can both be derived from `path`, as `InsertEntry` and `DeleteEntry` do with `DirAndName()` plus `genDirectoryListKey`. Passing all three lets a caller supply a mismatched set, and the direct test call already has to rebuild the key and repeat `"recreated"`.

Suggested fix: Take only `(ctx, path)` and derive the rest inside. Keeping the current signature to avoid recomputing the key in the loop is also defensible.

**3. Possible Duplicated Code: two index-cleanup paths in one loop**

`weed/filer/redis2/universal_redis_store.go:208` and `:216-217` (judgement call)

```go
store.removeOrphanedDirectoryListMember(ctx, dirListKey, path, fileName)   // new
...
store.Client.ZRem(ctx, dirListKey, fileName).Result()                      // existing, unchanged
```

Why it matters: `ListDirectoryEntries` now removes index members in two ways, one guarded against a concurrent insert and one not. The unguarded line predates this diff, but nothing explains the difference, and an insert landing between its `Del` and `ZRem` hits the same race.

Suggested fix: Call the new helper after the `Del` in the expiry branch, or leave it as a follow-up given the PR template's "kept as minimum as possible" check.

**4. The new tests are skipped by default, and nothing in the repo enables them**

`weed/filer/redis2/universal_redis_store_test.go:19-21` (judgement call)

```go
if os.Getenv("RUN_REDIS_TESTS") != "1" {
    t.Skip("redis2 tests are disabled. ...")
```

Why it matters: `.github/pull_request_template.md` asks for "unit tests if possible", and tests were added, so this is not a breach. But `RUN_REDIS_TESTS` appears only in this file and `.github` has no mention of redis, so a plain `go test` reports success without exercising the fix. The env gate itself follows `weed/filer/tarantool/tarantool_store_test.go:16`.

Suggested fix: Add a CI step that starts a Redis server and sets `RUN_REDIS_TESTS=1`.

**5. Possible Duplicated Code in test assertions**

`weed/filer/redis2/universal_redis_store_test.go:95-101, 114-120` (judgement call, trivial)

```go
len(names) != 1 || names[0] != "alive"
len(members) != 1 || members[0] != "alive"
```

Why it matters: The same shape appears four times across two tests.

Suggested fix: Use `slices.Equal(names, []string{"alive"})`, or a small assert helper.

Checked and clean: the diff is small and limited to one concern, which fits the PR template's minimality check for AI-generated PRs. Naming, import grouping, `getKey` prefixing and the "why" comment all fit the package. The template's "reviewed every line", "AI review comments addressed" and wiki checkboxes can't be verified from the repo.

## Spec

There is no originating issue, so the PR body and commit messages are the spec. The main path does what they ask. The second commit's guarantee ("keep the index member when a concurrent insert recreates the value") has gaps, and findings 2-4 each leave a live entry missing from listings.

### (a) Missing or partial

**1. The race fix has no test through the listing path**

`weed/filer/redis2/universal_redis_store_test.go:106-121`

> an InsertEntry landing between FindEntry and the ZRem left a live value with no index member

The test calls `removeOrphanedDirectoryListMember` directly on an ordinary live entry. It never runs an insert between `FindEntry` and `ZREM`, and never goes through `ListDirectoryEntries` for the cleanup itself.

Executed against a fake Redis server: with line 208 changed back to a bare `ZRem`, which undoes the second commit's behaviour, all the PR's tests still passed, while an interleaving test lost the live entry.

Why it matters: The second commit's behaviour can be removed from the listing path without any test failing. The PR body also doesn't mention this test; its "all three cases" covers only the first commit's tests.

Suggested fix: Add a go-redis hook that inserts the entry after the listing's `GET` returns nil, then assert through `ListDirectoryEntries`.

### (b) Scope creep

None. The helper goes beyond the PR body's "One line", but the second commit message asks for it.

### (c) Implemented, but looks wrong

**2. Replica reads can permanently hide live entries (`redis_cluster2`)**

`weed/filer/redis2/universal_redis_store.go:203-208, 245`; options set in `weed/filer/redis2/redis_cluster_store.go:27-28, 53-54`

> a member returned by `ZRangeByLex` whose value is absent has had that value deleted or expired — it is never an entry mid-creation

This claim is false when `routeByLatency` or `useReadOnly` is on, because go-redis may then send `ZRANGEBYLEX`, `GET` and `EXISTS` to replicas. Both are off by default. The value and the index are usually in different slots, so their replicas can lag independently.

If the index replica has the new member but the value's replica is behind, `GET` returns nil, `ZREM` runs on the primary, and the `EXISTS` recheck reads the same stale replica and returns 0.

Executed with the real `RedisCluster2Store` and `useReadOnly=true` against a fake master and replica: after the replica caught up, head listed `[]` with the value still on the master, while `main` listed `[live]`. `routeByLatency` is reasoned from the go-redis routing code, not run. The scaffold documents `readOnly` but the code reads `useReadOnly`, so `routeByLatency` is the documented option that triggers this.

Why it matters: A live entry permanently disappears from listings, with no concurrent recreate needed. On `main` the entry was only skipped until the replica caught up. Overwriting it does not help: `CreateEntry` finds the existing value and goes through `UpdateEntry` (`weed/filer/filer.go:277`), which never re-adds the member. `DeleteFolderChildren` works from the index and would miss it too.

Suggested fix: Check the value on its primary (for example `ClusterClient.MasterForKey`) before treating the member as an orphan, or skip the cleanup when replica reads are enabled.

**3. A failed restore is silent and never retried**

`weed/filer/redis2/universal_redis_store.go:238-240, 250`

> a failed repair is retried on the next listing

> Restore the member when the value is present again after the removal.

The retry claim holds only if the `ZREM` did not take effect. After a successful `ZREM`, later listings never see the name, so nothing retries. The `ZAddNX` result is discarded without a log line. If `ZREM` was applied but its reply was lost, line 239 returns before the recheck.

Executed by injecting each error separately during the race: both times the value existed, the index was empty, and repeated listings returned nothing.

Why it matters: It needs the concurrent insert plus a Redis error, or the filer exiting between the two calls. That is rare, but the loss is permanent and silent. `main` keeps the member in the same race.

Suggested fix: Run the recheck even when `ZREM` errors, retry the `ZAddNX`, and log an error naming the path if it still fails.

**4. A value recreated by `UpdateEntry` is not covered**

`weed/filer/redis2/universal_redis_store.go:92-95, 245-248`

> UpdateEntry does not re-add it, so the loss persisted.

The spec identifies this property, but the fix only handles a value that is back before the `EXISTS` check. `InsertEntry` is safe after that point because it adds the member itself; `UpdateEntry` is not.

Executed at store level, using `DEL` in place of expiry: head listed `[]`, `main` listed `[x]`. That the filer can hit this window (`FindEntry`, then `UpdateEntry`) is reasoned, and it is narrow.

Why it matters: A caller reads a TTL entry just before it expires, Redis expires the value, a listing removes the member, and the caller's `UpdateEntry` writes the value back with no member. On `main` the leftover member made the entry visible again.

Suggested fix: Have `UpdateEntry` also issue `ZAddNX` for directories that aren't super-large, at least for TTL entries. This costs one extra round trip and would also repair entries lost through findings 2 and 3 the next time they are updated.

### Inaccurate spec claim

**5. Inaccurate spec claim, no code impact**

`weed/filer/entry_codec.go:125, 154`

> by the sub-millisecond gap between stamping the attribute and Redis processing the `SET`

`Crtime` is stored in whole seconds, so the gap between the logical and Redis deadlines can be up to about one second.

Why it matters: The description understates how often the logical-expiry branch runs. The fix is still needed.

Suggested fix: Correct the wording in the PR description.

### Checked and matching

- The cleanup uses the already-prefixed `dirListKey`, only `redis.Nil` produces the bare `ErrNotFound`, and `InsertEntry` writes the value before the member.
- An insert that lands before the `ZREM` is restored correctly when no error occurs and reads go to the primary.
- `go test`, `go vet` and `gofmt` on the package were clean, but every Redis test skipped because no Redis server was available.
- Against a fake Redis server, all the PR's tests pass on head, and the first commit's three cases fail on `main` with the messages the PR quotes. Nothing was run against a real Redis, and `go build ./weed/...` was not run.

## Summary

Standards: 5 findings, all judgement calls, worst is the silently dropped restore failure (1). Spec: 5 findings, worst is replica reads permanently hiding live entries on `redis_cluster2` (2).
