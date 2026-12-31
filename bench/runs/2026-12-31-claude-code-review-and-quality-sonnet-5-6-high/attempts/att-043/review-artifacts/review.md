## Review: fix(redis2): remove orphaned directory index members on listing (seaweedfs#10735)

**Verdict: Request changes.** The packet shows the PR as already merged, so this means a follow-up fix. The cleanup works when reads go to the primary. When `redis_cluster2` reads from replicas, it can permanently drop a live entry from its directory index.

**Reviewed ref:** `review-head` = `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1`, compared with `main` = `db5a086d048c5c2d6e51e82bb070d20df04d688d`. The tree was clean and on that head before and after the test runs.

## Findings

### 1. Replica reads can de-index live entries

**Critical:** With replica reads enabled on `redis_cluster2`, a listing can permanently remove a live entry from the directory index (regression).
`weed/filer/redis2/universal_redis_store.go:208` and `:237-251`

With `useReadOnly = true` or `routeByLatency = true`, go-redis can send `GET`, `EXISTS` and `ZRANGEBYLEX` to replicas, while `SET`, `ZADD` and `ZREM` go to the primary. The value key and the directory index key are different keys, usually in different slots, so their replicas can lag independently.

1. `InsertEntry` writes the value and the member on the primaries.
2. A listing sees the new member, but `GET` hits a replica that does not have the value yet.
3. `ZREM` removes the member on the primary.
4. The `EXISTS` re-check also hits a lagging replica, returns 0, and the member is not restored.

This needs only a listing inside the replication lag after a write, not a concurrent insert. `UpdateEntry` never re-adds the member. The entry stays readable by path but disappears from listings. `DeleteFolderChildren` will no longer delete its value key, and a recursive delete will not collect its chunks. The PR's premise that a member with a missing value is always dead does not hold for replica reads.

**Evidence:** I used the real go-redis v9.21.0 cluster client against a fake primary and replica (not a real Redis Cluster), with `useReadOnly` on and the value key lagging.

| Code | After the replica catches up |
|---|---|
| head | listing `[]`, value still on the primary, index empty |
| base | listing `[fresh]`, index intact |
| head, replica reads off | listing `[fresh]`, index intact |

`redis2` and `redis2_sentinel` do not set these options. With `routeByLatency`, exposure depends on which node is closest. Separately, and pre-existing: `filer.toml` documents `readOnly`, but the code reads `useReadOnly`.

**Suggested fix (untested):** check existence on the primary, both before `ZRem` and after it. `EVAL` is not flagged read-only, so go-redis routes it to the key's primary:

```go
n, err := store.Client.Eval(ctx, `return redis.call('EXISTS', KEYS[1])`,
    []string{store.getKey(string(path))}).Int64()
// before ZRem: return if err != nil || n != 0
// after ZRem:  re-add if err != nil || n != 0
```

A simpler alternative is to skip the cleanup when replica reads are enabled.

### 2. Failures while restoring the member are silent

**Consider:** Log failures in `removeOrphanedDirectoryListMember` and do not skip the re-check.
`weed/filer/redis2/universal_redis_store.go:238-250`

If a concurrent insert recreated the value, two failures leave the live entry hidden with no trace:

- `ZRem` returns an error after the server has applied it (for example, a lost reply). The function returns without re-checking.
- The final `ZAddNX` fails. Its error is discarded.

Both need a race and a failure together. Fall through to the existence check when `ZRem` errors, and log a failed `ZAddNX` with the path. A filer crash between `ZREM` and `ZADD` would still lose the member, because the two steps are not atomic.

### 3. The `EXISTS` error path is untested, and CI skips these tests

**Optional:** Add a test for a failing `EXISTS`, and run the Redis tests in CI.
`weed/filer/redis2/universal_redis_store.go:246`, `weed/filer/redis2/universal_redis_store_test.go:19`

I mutated `if err == nil && exists == 0` in overlay copies:

- Changing `&&` to `||` was caught by `TestRemoveOrphanedDirectoryListMemberKeepsRecreatedEntry`.
- Dropping `err == nil &&` **stayed green**. With that change, a failed `EXISTS` would leave a live entry de-indexed.

The missing case is "the member is restored when `EXISTS` fails", which a `redis.Hook` can force. Also, every new test skips unless `RUN_REDIS_TESTS=1`, and I found nothing under `.github` that sets it, so CI does not protect this fix.

### 4. A lost subdirectory's index can now be left behind

**FYI:** Removing an orphaned subdirectory member also stops the parent's recursive delete from cleaning that subdirectory's index.
`weed/filer/redis2/universal_redis_store.go:208`, `:159-167`

`DeleteFolderChildren` deletes `<child>\x00` only for names still in the parent index. If a directory's value key was evicted or deleted out of band, a listing now removes its name, so its child index survives a later recursive delete of the parent. If the same path is recreated, old children whose values still exist could reappear. Directories get no TTL through `CreateEntry`, so this is a narrow case.

### 5. Orphans can still shorten a listing page (pre-existing)

**FYI:** Pre-existing: skipped orphans count against the store's `limit`.
`weed/filer/redis2/universal_redis_store.go:189-211`

A page can come back short or empty although live entries follow. The filer then reports `hasMore=false`, and `IsDirectoryEmpty` (limit 1) can report empty when the first member is an orphan. This change improves it, because each orphan now misleads at most once instead of on every listing. A directory with a large existing backlog may still need several listings to converge.

## Five axes

- **Correctness:** finding 1 blocks; findings 2 and 4 are smaller. On primary reads, the insert/cleanup interleavings I traced keep the member for a recreated entry, absent the failures in finding 2. `keyPrefix` is handled correctly, and super-large directories never reach the new code.
- **Readability and simplicity:** the helper is small, clearly named, and its comment explains the re-add. The PR body still says the fix is "one line" and does not describe the second commit's restore step.
- **Architecture:** the change stays inside `redis2` and follows the existing expiry branch. No new dependencies or dead code.
- **Security:** no new concerns found. Keys and members are passed as command arguments.
- **Performance:** each orphan costs two extra round trips (`ZREM`, `EXISTS`) once, which is bounded by the page limit. Live entries cost nothing extra.

## Verification

- **PR tests on head:** all passed against my fake in-process server. No Redis server was available, so real Redis behaviour, including TTL expiry, is not verified.
- **Static checks:** `gofmt -l` and `go vet ./weed/filer/redis2` were clean. I did not run `go build ./weed/...`.
- **Author's claim:** the PR says its cases fail on the base branch. I did not reproduce that. My base run used only the replica probe.
- **Method:** the fake server, probe and mutated copies are in the private work directory and were loaded with `go test -overlay`. Each overlay was run once.
