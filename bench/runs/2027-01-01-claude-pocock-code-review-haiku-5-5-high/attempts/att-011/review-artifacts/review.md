## Standards

**(a) Documented standards: none found.** The repo has no coding-standards file, and no project document describes how Go code should be written, so there are no hard violations. Every finding below is a baseline smell, which is a judgement call.

Checks run: the package compiles offline. All three new tests skip because they need `RUN_REDIS_TESTS=1` and a live Redis, so the new behaviour was not executed. The skip gate follows the `RUN_*_TESTS` pattern of `weed/filer/tarantool/tarantool_store_test.go`.

### Baseline smells

1. **Mysterious Name (judgement).** `weed/filer/redis2/universal_redis_store.go:237`, `removeOrphanedDirectoryListMember`, called at `:208`. The name promises only removal, but `:250` (`store.Client.ZAddNX(ctx, dirListKey, redis.Z{...})`) re-adds the member when the value has reappeared. The reason is stated only in the comment at `:242-244`. A maintainer reading the name could delete the re-add and reintroduce the race. Suggested name: something like `reconcileOrphanedListMember`, with a doc comment. Nit: `exists` (`:245`) holds an int64 count, not a boolean.

2. **Data Clumps (judgement).** `universal_redis_store.go:237`: `(ctx, dirListKey string, path util.FullPath, fileName string)`. All three values derive from `path`. `fileName` is the last segment of the path built at `:202`, and `dirListKey` is `store.getKey(genDirectoryListKey(dir))`, which every other site recomputes (`:68`, `:121`, `:136`, `:151`). This helper is the only one that takes a pre-built prefixed key beside an unprefixed path, which makes the pairing easy to get wrong. Suggested signature: `(ctx, path util.FullPath)`, with the key and name derived inside.

3. **Duplicated Code / inconsistent fix (judgement).** The TTL-expiry branch at `universal_redis_store.go:214-219` does `Del` (`:216`) then an unconditional `ZRem(ctx, dirListKey, fileName)` (`:217`). It is the same "drop this index member" operation the new helper performs at `:238`, but without the recreate guard. The fix was applied to the NotFound site only. The same lost-member race remains: a concurrent InsertEntry landing between `:216` and `:217` writes the value, its ZAddNX is a no-op because the member is still present, and `:217` then removes it. The entry exists but is hidden from listings. This needs a logically expired entry whose Redis key still exists and a narrow timing window, so it is rare in practice. Routing both sites through one helper would remove the divergence.

4. **Silent error handling (judgement).** Lines `:238-239` return on a ZRem error with no log. Line `:250` discards the ZAddNX result. Line `:246` treats an Exists error as "value present" and re-adds the member, an undocumented policy. The loop in the same function logs errors with `glog.V(0)` (`:206`), while `:217` discards its errors, so the precedent is mixed. Logging the errors, as `:206` does, and stating the error policy in the comment would make the behaviour explicit.

5. **Duplicated test assertions (nit).** `weed/filer/redis2/universal_redis_store_test.go`: the `indexMembers` plus `len != n || members[0] != ...` pattern repeats at `:99`, `:114` and `:140`, and the `listNames` pattern at `:95`, `:118` and `:136`. A shared assertion helper taking the expected slice would cover all of them. `TestRemoveOrphanedDirectoryListMemberKeepsRecreatedEntry` (`:106`) does not simulate a concurrent recreate: it inserts first and then calls the helper, so only the `Exists == 1` branch is exercised. The name overstates the scenario.

6. **Test fixture bypasses production construction (judgement, low).** Test line `:34`, `store := &UniversalRedis2Store{Client: client, keyPrefix: keyPrefix}`, followed by a manual `loadSuperLargeDirectories(nil)`. Production builds the store through `Redis2Store.initialize` (`weed/filer/redis2/redis_store.go`, `:42-52`), so the test setup can drift from the real one without any test failing.

Smells checked, none found: Speculative Generality (the helper has one production call site), Repeated Switches, Shotgun Surgery (the fix lives in one file), Message Chains, Middle Man, Refused Bequest, Divergent Change, Primitive Obsession (keys stay plain strings, as in the rest of the file).

## Spec

Spec source: the pull-request body (no originating issue exists).

Verified: `go test ./weed/filer/redis2` passes with the Redis tests skipped; `go vet` is clean. The spec's line references (`:56-74`, `:86`, `:99-102`, `:119-143`, `:178`, `:205-219`) match the code, and the diff touches only `redis2`. No Redis server was available, so Redis-dependent behaviour was judged by reading only.

**(a) Requirements missing or partial**

1. Spec: "A member cannot legitimately outlive a missing value… it is never an entry mid-creation." This is false under concurrency. Interleaving: listing GET returns NotFound; insert SET; insert ZAddNX is a no-op because the stale member is still present; listing ZREM. The result is a live value with no index member. The spec's "one line" fix would create this bug. The spec has no requirement covering it, so the PR body needs correcting. Refs: `universal_redis_store.go:56-74`, `:207-209`.

**(b) Behaviour not asked for (scope creep)**

1. `universal_redis_store.go:237-251` (`removeOrphanedDirectoryListMember`, commit 6c8fde664) adds an `EXISTS` check and a `ZAddNX` restore. The spec says "One line: `ZREM` the member in the not-found branch" and does not describe this path. The added code is justified by the race in (a)1, but it is not in the spec.
2. `universal_redis_store_test.go:106-121` (`TestRemoveOrphanedDirectoryListMemberKeepsRecreatedEntry`) is not in the spec's test list. It calls a helper that does not exist on `main`, so it cannot "fail on master" as the spec claims for the suite. It also does not exercise the interleaving, only the helper's restore branch.

**(c) Implemented, but looks wrong or weaker than the spec says**

1. `universal_redis_store.go:245-250`: if `EXISTS` errors, the code falls through and re-adds the member it just removed, so a transient error undoes the repair. The spec says "a failed repair is retried on the next listing", which implies the orphan stays removed. The fallback is conservative, since it never hides a live entry, but it is undocumented and contradicts the spec's description. Low severity.
2. Residual race, reasoned from command order and not executed: `L.ZREM < L.EXISTS(=1) < D.DEL < D.ZREM < L.ZAddNX` (L = listing, D = `DeleteEntry`). The restore re-adds a member for a deleted value. The next listing cleans it up through the NotFound branch, so it is self-healing. The check and the `ZAddNX` are not atomic; a Lua script or WATCH would be needed to close it. Ref: `universal_redis_store.go:237`.
3. Spec: "the index key does not exist for those directories at all… the new call is unreachable." `isSuperLargeDirectory` is loaded from config (`:31-37`). A directory that becomes super-large after its index was written keeps that index, and `ListDirectoryEntries` does not check the flag, so the new `ZREM` does run there. This is harmless, but the spec's claim is inaccurate.

---

**Summary.** Standards: 6 findings (0 documented-standard violations; 6 judgement calls). Worst within Standards: #3, the TTL-expiry branch that keeps the lost-member race. Spec: 6 findings (1 missing or partial, 2 scope creep, 3 implemented but wrong or weaker than stated). Worst within Spec: (a)1, the PR's premise that a member never outlives or coexists with a mid-creation value is false under concurrency.
