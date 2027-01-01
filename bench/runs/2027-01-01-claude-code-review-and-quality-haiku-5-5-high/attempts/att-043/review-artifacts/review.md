# Review: fix(redis2): remove orphaned directory index members on listing (seaweedfs/seaweedfs#10735)

**Reviewed ref:** `review-head` = `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1`. The checkout was clean (`git status --short` empty) and HEAD matches the packet head SHA. Range `main...review-head`: 2 files, +160/−0, 2 commits.

### Context

The per-directory child index in the redis2 store (ZSET at `<dir>\x00`) keeps members whose value key is gone. The change makes `ListDirectoryEntries` ZREM those members. Head commit `6c8fde664` adds a restore of the member when a concurrent insert recreates the value between the `GET` and the `ZREM`.

## Findings

### 1. Required: a failed restore silently drops a live entry from listings
`weed/filer/redis2/universal_redis_store.go:250`

The restore `ZAddNX` result is discarded, and it runs after the `ZREM` at `:238` has already removed the member. Sequence: the listing's `GET` returns nil; a concurrent `InsertEntry` writes the value and adds the member; the listing's `ZREM` removes that member; `EXISTS` returns 1; `ZAddNX` then fails with a transient error. The value is live but has no index member. Nothing re-adds it: listings iterate only members, `UpdateEntry` does not add members, and only a later `InsertEntry` on the same path does. The entry stays invisible with no error returned and no log line.

Suggested fix: return the restore error from `removeOrphanedDirectoryListMember` and have the caller break with it, so the listing fails and can be retried. Alternatively, retry the `ZAddNX` a bounded number of times. Keep the `ZREM` error path silent, since a missed cleanup is harmless.

Not a merge blocker on its own: the window needs a concurrent insert on the same path during the listing and a transient error on one specific command. But the head commit was written to close this case, and it still fails silently.

### 2. Nit: the restore ignores `isSuperLargeDirectory`
`weed/filer/redis2/universal_redis_store.go:250`

`InsertEntry` and `DeleteEntry` skip the index for super-large directories. The packet's claim that the new call is unreachable for them holds only for directories that never had an index. A directory switched to super-large config that still has stale members takes the `ZREM`. If a concurrent insert lands in that window, the restore writes a member into an index the store no longer maintains. The effect is one stray member, which `FindEntry` filters out of listings.

Suggested fix: gate the restore on `!store.isSuperLargeDirectory(dir)`, or accept it and note it.

### 3. Nit: the restore can re-add a member after a concurrent `DeleteEntry`
`weed/filer/redis2/universal_redis_store.go:245`

If `EXISTS` sees the value before a concurrent `DeleteEntry` deletes it, and that `DeleteEntry`'s `ZREM` runs before the restore `ZAddNX`, the restore leaves a member for a deleted entry. Listings do not show it, because `FindEntry` returns not found, and the next listing removes it. No action is needed beyond accepting the transient. It is noted because the restore is not conditional on why the member was removed.

### 4. Nit: the restore test name overstates what it exercises
`weed/filer/redis2/universal_redis_store_test.go:106`

`TestRemoveOrphanedDirectoryListMemberKeepsRecreatedEntry` inserts the entry first and then calls the helper. It therefore exercises only the `EXISTS == 1` restore branch, sequentially. It does not create the value between `GET` and `EXISTS`. It does not cover the `EXISTS == 0` early return or the `EXISTS`-error path. It runs only with `keyPrefix` empty, although the restore's `EXISTS` uses `getKey`.

Suggested fix: rename it to describe the branch (for example `RestoresMemberWhenValuePresent`) and add a `keyPrefix="sw:"` case. Without the restore, this test would fail because the member list would be empty, so it does guard the head commit's change.

## Checked and not a finding

- **Ordering invariant.** `InsertEntry` issues the value `SET` before `ZAddNX` (`:56-74`). The listing's `ZREM` precedes its `EXISTS`. If the value exists after the listing, either the insert's `ZAddNX` preceded the `ZREM` (the `EXISTS` sees the value and restores) or it followed the `ZREM` (the member is added). Final state: value present implies member present, subject to finding 1.
- **`ErrNotFound` identity guard.** `FindEntry` returns the bare sentinel only for `redis.Nil`. Transient errors do not enter the branch.
- **Key prefix.** `dirListKey` is already prefixed. The restore uses `dirListKey` for the index and `getKey(path)` for the value, which is consistent with `FindEntry`.
- **TTL-expired branch.** Unchanged by this range.

## Five axes

- **Correctness:** finding 1 (narrow window). The orphan-removal path is otherwise correct.
- **Readability:** clear. The restore comment explains why the value check exists.
- **Architecture:** the helper is small and local and follows the expiry branch's `ZREM` pattern. No feature logic leaks into shared code. Finding 2 is the only structural nit.
- **Security:** no input handling or external data flows. Not applicable.
- **Performance:** the orphan path now costs `GET` + `ZREM` + `EXISTS`, three sequential round trips where it previously cost one `GET`. The cost is bounded by the orphan count, and each orphan is removed once. No new N+1 beyond the existing per-member `GET`. FYI only.

## Pre-existing (not regressions)

- None reported from this range. The `redis3` issues in the packet are outside `main...review-head` and were not reviewed.
- The TTL-expired branch discards its `Del` and `ZRem` errors. This predates the change. The orphan cleanup now heals a missed `ZRem` on the next listing, so the impact is reduced.

## Verification

- **Checkout:** clean and on `review-head` = `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1`.
- **`go test -count=1 -v ./weed/filer/redis2`** (offline environment per the execution policy): the package builds. All three Redis-backed tests SKIP, because `RUN_REDIS_TESTS` is unset and no `redis-server` is installed on this machine. **None of the Redis behavior was executed here, and the PR's before/after failure output was not reproduced.**
- **`go vet ./weed/filer/redis2`:** clean.
- **Condition-inversion experiment: not performed.** Without Redis every run would skip, so a mutation would stay green by construction. The policy permits a disposable copy in the work directory, but that run would be uninformative here. Reasoned by reading instead: removing the `ZREM` fails the orphan test; removing the restore fails the recreated-entry test; inverting `exists == 0` fails the orphan test (the member is re-added) and the recreated-entry test. These are not executed.
- **Clone:** unchanged. `git status --short` was empty after the runs.
- **Method:** single-pass review by the orchestrating agent, without worker subagents. The diff is 160 lines across two files.

## Merge recommendation

**Request changes (post-merge follow-up for finding 1).** The direction is right and the orphan cleanup is correct. Fix finding 1 before relying on this under flaky Redis. Findings 2 to 4 are optional. The packet says the PR is already merged, so treat finding 1 as a follow-up change, not a revert.
