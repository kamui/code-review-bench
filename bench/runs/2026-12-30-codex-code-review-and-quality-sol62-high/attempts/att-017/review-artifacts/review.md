## Review: fix(redis2): remove orphaned directory index members on listing

**Request changes.** Listing can permanently remove a live file from its directory index.

### Findings

**Critical:** Redis Cluster can permanently hide a live entry when a replica lags. `weed/filer/redis2/universal_redis_store.go:245–247`

`redis_cluster_store.go:53–54` allows replica reads. After an insert succeeds, the directory member can be visible while the value replica still misses both `GET` and `EXISTS`. `ZREM` writes to the primary, and the second miss skips restoration. Once replication catches up, future listings have no member to revisit.

Require an authoritative primary read for cleanup decisions. Skip cleanup when that guarantee is unavailable and test a stale replica miss against a live primary.

**Critical:** An interrupted cleanup can undo a successful insert. `weed/filer/redis2/universal_redis_store.go:238–250`

An insert between the missing `GET` and `ZREM` writes the value and finds the old member, so its `ZAddNX` does nothing. If the listing context is canceled after removal, both the recheck and restoration use the canceled context. A lost `ZREM` reply also causes an immediate return. The live value stays unlisted because `UpdateEntry` only writes the value.

Use an atomic conditional removal on the primary when both keys share a slot. Defer cross-slot cleanup until it can preserve membership across failures. Add a test that interrupts cleanup after Redis applies the removal and verifies the recreated entry remains listable.

### Five-axis assessment

- **Correctness.** The new cleanup handles missing and Redis-expired values with the configured prefix. Both findings are regressions. The base skipped missing values and retained their members.
- **Readability.** The helper explains why an insert can succeed without adding a member.
- **Architecture.** Cleanup belongs in redis2. The universal client spans deployments with different read consistency and transaction guarantees.
- **Security.** Redis commands use separate key and member arguments. The diff introduces no new credentials or dependencies.
- **Performance.** Each ordinary orphan adds two sequential round trips for removal and rechecking. Successful cleanup saves a value lookup on every subsequent scan. The existing page limit still applies before filtering.

### Verification

Reviewed `main...review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1`. The checkout was clean before and after review. `git diff --check` passed.

`go test -count=1 -v ./weed/filer/redis2` compiled and passed offline. All live Redis cases skipped. The author reports Redis 8.x before-and-after results for deletion and TTL expiry. The recreation test exercises successful restoration only. The execution policy did not authorize testing a disposable copy, so I skipped condition inversion.
