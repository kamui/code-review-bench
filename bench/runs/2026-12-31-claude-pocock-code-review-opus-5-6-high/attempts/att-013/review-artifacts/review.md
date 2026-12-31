# Review of `main...review-head`: redis2 orphaned directory index members

## Standards

No hard violations of a documented standard. There are two judgement calls. The only standards document in the repo is `.github/pull_request_template.md`.

**1. The result of the compensating write is silently discarded** (`weed/filer/redis2/universal_redis_store.go:245-250`, judgement call: undocumented convention, not a baseline smell)

```go
exists, err := store.Client.Exists(ctx, store.getKey(string(path))).Result()
if err == nil && exists == 0 {
	return
}

store.Client.ZAddNX(ctx, dirListKey, redis.Z{Score: 0, Member: fileName})
```

The file's only other index `ZAddNX`, in `InsertEntry` (`:68-70`), checks and wraps its error. The file does ignore errors on best-effort deletes, and the ignored `ZRem` error at `:238` fits that pattern because the next listing retries it. This write is different: it repairs a removal that has already happened.

**Why it matters:** If the `ZAddNX` fails, for example because the connection drops after the `ZRem`, a recreated entry disappears from listings and nothing is logged. No later listing can retry, because listings only visit index members. This is the loss commit 6c8fde664 set out to prevent.

**Suggested fix:** Log the failure with `glog.ErrorfCtx` and let the listing continue. Also extend the comment to say that an `Exists` error deliberately falls through to the re-add; it currently explains only the "value present" case.

**2. The new tests never run by default** (`weed/filer/redis2/universal_redis_store_test.go:19-21`, judgement call, low priority)

```go
if os.Getenv("RUN_REDIS_TESTS") != "1" {
	t.Skip("redis2 tests are disabled. ...")
}
```

`.github/pull_request_template.md` asks for "unit tests if possible". The tests exist, so this is not a breach, and the gate follows `weed/filer/tarantool/tarantool_store_test.go:16`. However, nothing else in the repo sets `RUN_REDIS_TESTS`: no workflow, Makefile or script.

**Why it matters:** All of the new tests skip in CI, so a green run says nothing about this fix or a later regression of it.

**Suggested fix:** Optional: set `RUN_REDIS_TESTS=1` in a CI job that has a Redis service. The in-tree `tempredis` helper is an alternative only if it works, and the PR body says it hangs on current Redis versions.

**Checked and passed:** the change is minimal and includes tests, as the PR template asks. `gofmt` and `go vet ./weed/filer/redis2` are clean. Import grouping, `getKey` prefix handling and naming match the surrounding code. No baseline smell is worth reporting.

## Spec

There is no originating issue, so the spec is the PR body plus the two commit messages. Nothing the spec asked for is missing, and there is no scope creep: commit 6c8fde664 explicitly asks for the restore step. There are two findings where the behaviour looks wrong.

**1. With replica reads enabled, replication lag can permanently remove live entries from listings** (`weed/filer/redis2/universal_redis_store.go:245`, reached from `:203-208`; introduced by this change)

> a member returned by `ZRangeByLex` whose value is absent has had that value deleted or expired — it is never an entry mid-creation.

> Restore the member when the value is present again after the removal.

`redis_cluster2` supports `useReadOnly` and `routeByLatency` (`redis_cluster_store.go:27-28, 53-54`). With either one set, go-redis can send `GET`, `EXISTS` and `ZRANGEBYLEX` to replicas. The value key and the index key hash to different slots, so they can sit on different shards that replicate independently. The Spec reviewer observed this sequence on head with a fake two-shard cluster:

1. `InsertEntry` runs `SET` on master 1 and `ZADD` on master 2. Replica 1 lags.
2. A listing gets the member from replica 2, but `GET` on replica 1 returns nil, so `FindEntry` returns `ErrNotFound`.
3. `ZREM` goes to master 2. The `EXISTS` re-check goes to the same lagging replica 1 and returns 0, so nothing is restored.
4. Replica 1 catches up. `FindEntry` now succeeds, but the entry is never listed.

On `main` the entry is skipped once and reappears when the replica catches up. Both options are off by default. The scaffold documents `readOnly`, but the code reads `useReadOnly`, so that scaffold line has no effect (pre-existing). `routeByLatency` does work as documented.

**Why it matters:** A temporary stale read becomes a permanent loss from the index. Overwriting the file does not repair it, because `CreateEntry` on an existing path calls `UpdateEntry`, which never touches the index. From reading the code, a recursive delete also relies on the listing and index, so it would miss the value key and its chunks.

**Suggested fix:** Run the `EXISTS` re-check against the master, for example through `(*redis.ClusterClient).MasterForKey` when the client is a cluster client. Alternatively, skip the cleanup when replica reads are enabled.

**2. An `UpdateEntry` that lands after the cleanup leaves a live value with no index member** (`weed/filer/redis2/universal_redis_store.go:246-248`, with `UpdateEntry` at `:92-95`; introduced by this change)

> UpdateEntry does not re-add it, so the loss persisted.

Commit 6c8fde664 names this hazard but handles only a racing `InsertEntry`. The Spec reviewer observed this sequence on head with a fake server:

1. A writer reads a live TTL entry through `Filer.FindEntry`, as gRPC `UpdateEntry` and `CreateEntry` both do.
2. Redis expires the value key.
3. A listing gets nil, runs `ZREM`, sees `EXISTS` = 0 and returns.
4. The writer finishes with `Store.UpdateEntry`, which only runs `SET`. The value is live but has no index member.

On `main` the member was still in the index, so the update made the entry visible again. The likelihood is low: the writer's read-to-write window has to span the Redis expiry, and a listing has to land inside it. gRPC `UpdateEntry` does chunk cleanup inside that window, and listings do not take its path lock.

**Why it matters:** When it happens, the loss is silent and lasts until something calls `InsertEntry` on that path again. Further updates do not repair it.

**Suggested fix:** Have the store's `UpdateEntry` also run `ZADD NX`, for example by delegating to `InsertEntry`, at the cost of one extra round trip per update. This would also let a later overwrite repair Spec finding 1, but it does not replace that fix.

**Claims that hold:**
- **Core fix:** the orphan and TTL tests fail on `main` and pass on head against the fake server. They were not run against a real Redis, because none was available.
- **Racing inserts:** an `InsertEntry` landing just before the `ZREM` or just before the `EXISTS` survives.
- **`keyPrefix`:** the index key and the `EXISTS` key are both prefixed.
- **Transient errors:** they cannot trigger the cleanup.
- **Super-large directories:** they never reach the new code when the setting is used as documented.

**Out-of-date PR text (no code change needed):** "One line", "The `ZREM` result is discarded" and "all three cases" predate the second commit. The "sub-millisecond gap" can be almost a second, because `Crtime` is stored in whole seconds.

## Summary

Standards: 2 findings, the worst being the unlogged failure of the compensating `ZAddNX`. Spec: 2 findings, the worst being the permanent loss of live entries from listings when replica reads are enabled.
