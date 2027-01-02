## Review: fix(redis2): remove orphaned directory index members on listing (seaweedfs/seaweedfs#10735)

**Reviewed ref:** `review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1`, range `main...review-head` (merge-base `db5a086d048c5c2d6e51e82bb070d20df04d688d`), 2 files, +160 / −0. `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after every command; the clone was not modified.

**Verdict: Request changes.** One required item (finding 1). It only affects `redis_cluster2` with replica reads enabled, but there it turns a transient stale read into a live entry that stays missing from listings. For standalone and sentinel deployments the change is correct and a clear improvement, and the fix for finding 1 is small.

### Context

`ListDirectoryEntries` skipped index members whose value key was gone and left them in the per-directory ZSET, so under a TTL workload the index grew without bound and every listing paid one `GET` and one `V(0)` log line per dead name. Commit 1 adds a `ZREM` in the not-found branch. Commit 2, answering the two bot reviews, moves that into `removeOrphanedDirectoryListMember`, which removes the member, rechecks the value with `EXISTS`, and re-adds the member if the value is there or the check failed.

### Findings

Ordered by leverage. Finding 1 is a regression from this change; finding 4 and the scaffold note inside finding 1 are pre-existing and labelled as such.

**1. `weed/filer/redis2/universal_redis_store.go:207-208` (helper at `:237-251`) — the repair deletes index members of live entries when reads are served by replicas. Regression introduced by this change.**

`redis_cluster2` passes `useReadOnly` / `routeByLatency` into `redis.ClusterOptions` (`redis_cluster_store.go:49-56`). With either set, go-redis v9.21.0 routes read-only commands to a replica (`osscluster.go:2399-2403`), so the `GET` in `FindEntry` and the new `EXISTS` recheck at `:245` can both be answered by a replica, while `ZREM` always goes to the master. The value key and the directory index live in different slots, so their replicas lag independently.

Sequence: a file is created (`SET` on shard A, `ZADD` on shard B); a listing reads the member from B, then `GET`s the value from a replica of A that has not received the `SET` yet (lag, or a replica mid-resync serving stale data) and gets `redis.Nil`. On `main` the entry is skipped for that one listing and reappears when the replica catches up. At this head the member is `ZREM`ed on the master, the `EXISTS` recheck asks a replica again and still sees nothing, and the helper returns. The value is intact on the master but has no index member, so the entry is gone from every later listing until something calls `InsertEntry` on that path again (`UpdateEntry` does not re-add it), and `DeleteFolderChildren` will no longer delete its value.

I reproduced the logic with an in-memory stand-in for the client in which value-key reads are stale during one listing (details under Verification): listing during the lag `[]`, index afterwards `[]`, listing after the replica catches up `[]`, value still present on the master. I could not run this against a real cluster, so the go-redis routing is from reading the library, not from observation.

The not-found decision is only sound when it is read-your-writes consistent. Suggested fix, either of:
- make the confirming check on the master: in the cluster case use `ClusterClient.MasterForKey(ctx, valueKey)` (`osscluster.go:2481`) for the `EXISTS`, so a stale `GET` is corrected by the restore path that is already there; or
- record at `RedisCluster2Store.initialize` that replica reads are enabled and skip the repair in that mode.

Context, pre-existing and not part of this diff: `weed/command/scaffold/filer.toml:288` documents the option as `readOnly`, but the store reads `useReadOnly`, so a user who copies the scaffold key does not get replica reads; `routeByLatency` does enable them.

**2. Consider: `weed/filer/redis2/universal_redis_store_test.go:19-21` — the three new tests never run in CI, and one branch of the helper has no test at all.**

Every test skips unless `RUN_REDIS_TESTS=1`, and no workflow under `.github/workflows` sets it or starts a Redis. That matches the tarantool convention the description cites, but it means the regression tests for this fix protect nothing in automation. By experiment: with the recheck inverted (`exists == 0` → `exists != 0`) the suite as shipped still reports `ok` because every test skips.

The tests themselves are good when they run. Driven against an in-memory stand-in for the seven commands the store uses, they pass at head and fail for both `exists != 0` and `&&` → `||`. One mutation survives even then: `err == nil && exists == 0` → `err != nil || exists == 0`, i.e. dropping the "restore the member when `EXISTS` fails" behaviour. Missing test case: `EXISTS` returns an error after the `ZREM` → the member is put back.

Suggested fix: the store only touches `Get`, `Set`, `Del`, `Exists`, `ZAddNX`, `ZRem` and `ZRangeByLex` through `redis.UniversalClient`, so a small fake that embeds the interface (about 150 lines, no new dependency) lets these tests run on every `go test`, and lets the error path be injected, which a live server cannot do. Keeping the live-Redis variant behind the env var alongside it is fine.

**3. Optional: `weed/filer/redis2/universal_redis_store.go:245-250` — the remove-then-recheck is still not atomic; two narrow windows remain.**

I checked the `InsertEntry` interleavings and the recheck does close that race on a single master: if the insert's `SET` lands before the `EXISTS`, the helper (or the insert's own `ZAddNX`) restores the member; if it lands after, the insert's `ZAddNX` runs after the `ZREM` and adds it. What is left:

- `UpdateEntry` is `SET` only. If it lands after the `EXISTS` returned 0, the value exists with no member. This needs the value to vanish between the updater's `FindEntry` and its `SET` with a whole listing in between, so it is rare, but on `main` the surviving member made that update visible again.
- The helper uses the listing's `ctx`. If that is cancelled between the `ZREM` and the `EXISTS` (client disconnects mid-listing), go-redis fails both follow-up commands before sending them (`internal/pool/pool.go:1107-1113`), so the member stays removed without the recheck having happened.

Neither needs to block. Running the recheck and restore under `context.WithoutCancel(ctx)` removes the second; a one-line comment on the helper stating that the `UpdateEntry` window is accepted would stop the next reader from assuming the repair is atomic.

**4. FYI (pre-existing, not introduced here): `weed/filer/redis2/universal_redis_store.go:214-219` — the logical-expiry branch has the same race with a worse outcome.**

It `DEL`s the value and `ZREM`s the member based on the entry it read earlier. An `InsertEntry` for the same path that lands between the `GET` and the `DEL` has its fresh value deleted, not just its index member. The second commit fixed this class of race for the not-found branch only. No action needed in this PR; worth a follow-up if the author is in this code anyway.

**5. Nit: the PR description no longer matches the code.**

It still says the fix is "One line: `ZREM` the member in the not-found branch", that "the `ZREM` result is discarded", and that a member whose value is absent "is never an entry mid-creation". After the second commit the fix is a helper with three commands, the `ZREM` error is checked, and the helper exists because that last claim was shown not to hold under concurrency. It also lists two tests where there are three. If this is squash-merged with the description as the message, history will describe the first commit only.

### The five axes

- **Correctness.** The core fix is right: `dirListKey` is already prefixed, the value key is built the same way `FindEntry` builds it, and only the bare `filer_pb.ErrNotFound` sentinel reaches the helper, so a transport error still breaks out of the loop. The recheck closes the `InsertEntry` race raised in the earlier reviews on a single master. It does not hold when reads come from replicas (finding 1), and two narrow windows remain (finding 3).
- **Readability.** Good. The helper has a clear name and the comment explains the one non-obvious thing (why a present value means the member must go back). No dead code.
- **Architecture.** Fits the store: one private helper next to its only caller, no new dependency, no new abstraction. The description's reason for not using Lua or `MULTI` (two keys in different slots on the cluster store) holds.
- **Security.** Nothing new. No input handling, secrets, or auth paths are touched; the test reads only `RUN_REDIS_TESTS` and `REDIS_ADDR`.
- **Performance.** An orphan now costs three sequential round trips once (`GET`, `ZREM`, `EXISTS`) where it used to cost one `GET` on every listing forever, so this is a net win. The per-member `GET` loop is pre-existing.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements
- [ ] Edge cases handled — replica reads on `redis_cluster2` (finding 1)
- [x] Error paths handled — `ZREM` failure leaves the member; `EXISTS` failure restores it
- [ ] Tests cover the change adequately — skipped in CI; `EXISTS`-error restore untested (finding 2)

#### Readability
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [x] No unnecessary complexity

#### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it (not a refactor)
- [x] No feature logic in shared modules; file stays within a healthy size (259 lines)

#### Security
- [x] No secrets in code
- [x] Input validated at boundaries (none added)
- [x] No injection vulnerabilities
- [x] Auth checks in place (not applicable)
- [x] External data sources treated as untrusted (not applicable)

#### Performance
- [x] No N+1 patterns added (the existing per-member `GET` is unchanged)
- [x] No unbounded operations
- [x] Pagination on list endpoints (unchanged)

#### Verification
- [ ] Tests pass — not established here: every new test skips without a Redis server
- [x] Build succeeds — the package compiles and `go vet ./weed/filer/redis2` and `gofmt -l` are clean; the repo-wide `go build ./weed/...` could not be run offline
- [ ] Manual verification done — the author reports fail-on-master / pass-with-change against `redis-server 8.x` for the two listing tests; that output predates the second commit and does not include the third test

#### Verdict
- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

### Verification

What I ran, all from the clone root with the offline Go settings, against `6c8fde664`:

| Run | Result |
| --- | --- |
| `go test -count=1 ./weed/filer/redis2` (shipped tests) | `ok`; all three tests skip (no Redis, `RUN_REDIS_TESTS` unset) |
| `go vet ./weed/filer/redis2`, `gofmt -l weed/filer/redis2` | clean |
| Shipped tests, source mutated `exists == 0` → `exists != 0` | `ok` — every test skips, mutation survives |
| Author's tests on an in-memory client, head source | all 3 pass |
| Same, `exists == 0` → `exists != 0` | all 3 fail |
| Same, `&&` → `\|\|` | `TestRemoveOrphanedDirectoryListMemberKeepsRecreatedEntry` fails |
| Same, `err == nil && exists == 0` → `err != nil \|\| exists == 0` | all pass — mutation survives |
| My probe: value-key reads stale during one listing | live entry missing from the index and from later listings |
| My probe: `EXISTS` errors after the `ZREM` | member restored, as the code intends |

How the condition-inversion experiment was done: the clone is read-only, so nothing in it was edited or restored. The mutated copies of `universal_redis_store.go`, a copy of the author's test file with only the connection setup swapped for an in-memory client, that client, and my two probes all live in the private work directory and were applied with `go test -overlay`. The in-memory client implements only the seven commands the store calls.

Limits: no Redis server was available, so the tests never ran against real Redis here, the TTL test exercised my stand-in's expiry rather than Redis's, and the replica-read scenario in finding 1 was reproduced against the stand-in with the routing taken from reading go-redis, not from a live cluster. No review workers were used; this is a single-reviewer read.
