## Review: fix(redis2): remove orphaned directory index members on listing (seaweedfs/seaweedfs#10735)

**Verdict: Request changes.** One required fix: in `redis_cluster2` with replica reads enabled, the new cleanup can permanently drop a live entry from directory listings. On a single Redis, sentinel, or a cluster without replica reads, the change is correct and I found no way to lose a live entry short of a cancelled request coinciding with a re-insert (third comment).

**Reviewed ref:** `review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1`, range `main...review-head` (merge-base `db5a086d048c5c2d6e51e82bb070d20df04d688d`). `git status --short` was empty and `HEAD` matched the PR head before and after every run.

### Context

- [x] I understand what this change does and why

`ListDirectoryEntries` now removes a directory-index member whose value key is gone, instead of skipping it forever. The second commit adds a recheck: after the `ZREM`, if the value exists again, the member is re-added, so an insert that lands mid-cleanup is not lost. 2 files, +160 lines, one logical change.

### Findings

Ordered by importance. No prefix means required before merge.

1. **`weed/filer/redis2/universal_redis_store.go:237-251` (called from `:208`) — required, regression.** The cleanup trusts two reads that `redis_cluster2` may serve from a replica. With `useReadOnly` or `routeByLatency` set (`redis_cluster_store.go:27-28`, `:53-54`), go-redis sends read-only commands (`GET`, `ZRANGEBYLEX`, `EXISTS`) to replica nodes and `ZREM` to the master (`osscluster.go` `cmdNode` → `slotReadOnlyNode`; `RouteByLatency` forces `ReadOnly`). If the value shard's replica has not yet applied an entry's `SET` while the index shard's replica already shows the member, `FindEntry` returns `ErrNotFound`, the member is removed on the master, and the `EXISTS` recheck at `:245` reads the same lagging replica, gets 0 and skips the restore. The live entry is then absent from every later listing until something calls `InsertEntry` on that path again; `UpdateEntry` does not re-add it. On `main` the same stale read only hid the entry for that one listing. Reproduced with an in-memory fake client added through a build overlay: on head the master index ends empty with the value live; on `main` the member survives and the entry is listed once the replica catches up. Fix: take the destructive decision from the master. For example, when `store.Client` is a `*redis.ClusterClient`, run the recheck through `MasterForKey(ctx, key)`; or have `RedisCluster2Store.initialize` record `readOnly || routeByLatency` and skip the cleanup in that mode. Add a test for whichever you choose.

2. **Consider:** `weed/filer/redis2/universal_redis_store_test.go:19-21` — every test in the new file skips unless `RUN_REDIS_TESTS=1`, and nothing under `.github/` sets it or starts a Redis, so the new logic has no coverage in CI. Condition inversion experiment: changing `exists == 0` to `exists != 0` at `universal_redis_store.go:246` leaves `go test ./weed/filer/redis2` green (all four cases skip). Missing test case: one that runs without a server and fails when the restore condition is inverted. A small fake that embeds `redis.UniversalClient` and implements `Get`, `Set`, `Del`, `Exists`, `ZAddNX`, `ZRem` and `ZRangeByLex` is enough: my scratch version kills this mutant, needs no new dependency, and can drive the real interleaving (an insert landing between the listing's `GET` and its `ZREM`), which `TestRemoveOrphanedDirectoryListMemberKeepsRecreatedEntry` only approximates by calling the helper with the value already present.

3. **Optional:** `weed/filer/redis2/universal_redis_store.go:245-250` — the recheck and the restore run on the request `ctx`, and the restore's result is dropped. If the listing's context is cancelled, or Redis times out, after the `ZREM` at `:238`, `EXISTS` fails, the fall-through `ZAddNX` fails on the same context, and nothing is logged. Combined with a concurrent re-insert, that loses the member the second commit set out to protect (reproduced with the fake: value live, index empty). The window is narrow, but closing it is cheap: run the two repair calls on `context.WithoutCancel(ctx)` and log a failed restore. A one-line comment saying that an `EXISTS` error deliberately falls through to the restore would also help; `err == nil && exists == 0` otherwise reads like an oversight.

4. **Nit:** PR description — it still describes the first commit only: "One line: `ZREM` the member", "The `ZREM` result is discarded", two tests, and the argument that a member with a missing value "is never an entry mid-creation", which the second commit walks back. Update it to cover the helper, the recheck-and-restore and the third test before it becomes the squash message.

5. **FYI** (pre-existing, not introduced by this change): `weed/filer/redis2/universal_redis_store.go:214-219` — the logical-expiry branch has the same check-then-act gap that the second commit closes for the not-found branch, and no recheck: a re-insert landing between the `GET` and the `DEL` has its new value deleted. In `redis_cluster2` with replica reads it also acts on a possibly stale value. Unchanged here; worth a follow-up alongside the fix above.

6. **FYI** (pre-existing): `weed/command/scaffold/filer.toml:288` documents `readOnly` for `[redis_cluster2]`, but `redis_cluster_store.go:27` and `:40` read `useReadOnly`, so the documented key does nothing. `routeByLatency` (`filer.toml:290`) is the documented switch that exposes the replica-read problem above.

### The five axes

**Correctness**
- [x] Change matches spec/task requirements — orphans are removed, with and without `keyPrefix` (confirmed with the fake; `main` leaves `[alive orphan]`, head leaves `[alive]`).
- [ ] Edge cases handled — replica-routed reads are not (comment 1).
- [ ] Error paths handled — cancelled context after the `ZREM` (comment 3).
- [ ] Tests cover the change adequately — they exist but never run in CI (comment 2).

The recheck-and-restore ordering is sound when reads are consistent: every `ZREM` is followed by an `EXISTS` from the same caller, and a `SET` that lands after that `EXISTS` is followed by its own `ZAddNX`. The case both bots raised (insert between `GET` and `ZREM`) is fixed; the fake confirms the member survives. A restore that races a delete leaves an orphan, which the next listing removes. Directories cannot hit the TTL path (`filer.go:232-234` zeroes `TtlSec`), and super-large directories never reach the new code.

**Readability**
- [x] Names are clear and consistent
- [x] Logic is straightforward — apart from the uncommented error fall-through (comment 3).
- [x] No unnecessary complexity

**Architecture**
- [x] Follows existing patterns — a small private helper beside the listing; no new dependency.
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it — not a refactor.
- [x] No feature logic in shared modules; file stays within a healthy size (259 lines).

No dead code introduced.

**Security**
- [x] No secrets in code
- [x] Input validated at boundaries — no new inputs; the member name and key come from the store's own index.
- [x] No injection vulnerabilities
- [x] Auth checks in place — unchanged.
- [x] External data sources treated as untrusted — except that a replica's answer is treated as authoritative for a destructive write (comment 1).

**Performance**
- [x] No N+1 patterns — none added; the per-member `GET` predates the change.
- [x] No unbounded operations — the cleanup costs `ZREM` + `EXISTS` once per orphan (trace: `ZRANGEBYLEX GET GET ZREM EXISTS`), bounded by the page `limit`; afterwards listings get cheaper, which is the point of the change.
- [x] Pagination on list endpoints — lexical paging is unaffected by removing members.

### Verification

- [x] Tests pass — `go test -count=1 -v ./weed/filer/redis2` on the clean head: `ok`, but all four cases **skip** (no Redis available here), so this says nothing about behaviour.
- [ ] Build succeeds — only `./weed/filer/redis2` was compiled (with its tests); the wider build needs modules that are unavailable offline.
- [ ] Manual verification done — the author reports three cases failing on `main` and passing with the change against `redis-server 8.x`; I could not repeat that without a Redis.

What I ran instead, all through `go test -overlay` with scratch files in the private work directory (the clone was never modified):

| Run | Result |
| --- | --- |
| Head, PR tests only | green, 4 skips |
| Head with `exists == 0` inverted, PR tests only | green, 4 skips — mutation survives |
| Head + in-memory fake probes | orphan removed: pass; insert between `GET` and `ZREM`: pass; stale replica read: **fail** (live entry lost); cancel after `ZREM` with re-insert: **fail** |
| `main` + same probes | orphan removed: fail (the bug being fixed); the other three pass |
| Inverted head + same probes | orphan removed and insert-between: fail — the fake kills the mutant |

The stale-replica probe models replica routing inside the fake; it was not run against a real cluster. The routing itself is read from go-redis v9.21.0 source.

### Verdict

- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

Required: comment 1. Comments 2 and 3 are worth doing in the same push, since the fix for 1 adds a branch that should have a test that actually runs. The rest is optional or informational.
