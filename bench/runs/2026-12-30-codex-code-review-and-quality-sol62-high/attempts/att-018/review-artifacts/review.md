## Review: fix(redis2): remove orphaned directory index members on listing

### Context

Reviewed SeaweedFS #10735, `main...review-head` at `6c8fde6642cd428e884cc9c9d88c9aaa189c4bf1`. The change removes stale names after a missing value lookup and tries to preserve concurrent recreations.

### Correctness

**Critical:** Require a primary read before declaring a member orphaned. `weed/filer/redis2/universal_redis_store.go:245–247`

With `redis_cluster2` replica reads enabled, the directory index can be current while the value replica lags a completed insert. Both `GET` and `EXISTS` can report absence while `ZREM` succeeds on the primary. Once replication catches up, direct lookup works but subsequent listings have no member to revisit. `redis_cluster_store.go:52–55` enables this routing through `useReadOnly` or `routeByLatency`.

Route the repair check to the value key’s primary or skip cleanup when authoritative reads are unavailable. Test a stale replica miss with a live primary value.

**Critical:** Restore directory membership on updates that outlive the old TTL. `weed/filer/redis2/universal_redis_store.go:208`

The filer can read an existing entry before expiry and choose `UpdateEntry` for an overwrite (`weed/filer/filer.go:239–277`). If Redis expires the old value and a listing finishes cleanup before the overwrite lands, `UpdateEntry` only runs `SET` (lines 92–94). The overwrite succeeds but stays invisible to listings. Previously the retained member made that write discoverable.

Reuse `InsertEntry`’s membership step for updates, including the super-large-directory guard. Test an update that writes a fresh value after expiry and cleanup, then list the directory.

**Critical:** Make removal recoverable when Redis loses a reply or restoration fails. `weed/filer/redis2/universal_redis_store.go:238–250`

After a listing misses the value, a concurrent insert can finish while the old member still exists, making its `ZAddNX` a no-op. If Redis applies `ZREM` but the client loses the reply and retries fail, line 239 skips repair. A failed `ZAddNX` at line 250 has the same effect. The next listing cannot retry because it enumerates only surviving members.

Use atomic conditional removal for colocated keys. For cross-slot keys, record pending repairs before removal and retry uncertain outcomes until absence or restored membership is confirmed. Cover an applied `ZREM` with a lost reply and a failed restore.

All three findings concern the new missing-value cleanup. The separate logical-expiry branch already deleted values and members on `main`.

### Readability

The helper name and comment explain why cleanup checks for recreation after removal. The tests check both listing results and stored membership.

### Architecture

The change stays in redis2, reuses prefixed keys and adds no dependencies or dead code. The repair depends on write ordering across both insert and update paths.

### Security

The new commands pass keys and members as separate Redis arguments. I found no new credential exposure or authorization change.

### Performance

Each missing value adds two serial Redis calls on successful cleanup, plus a third for restoration. Live entries keep their existing read cost. Successful cleanup saves a lookup and log entry on each later listing.

### Verification

I verified a clean `review-head` at the pinned SHA before testing and after review. `git diff --check main...review-head` passed. The offline `go test -v -count=1 ./weed/filer/redis2` built the package and exited successfully. All Redis cases skipped because a server was unavailable. The author reports before-and-after Redis 8 results for deletion and TTL expiry. The recreation test exercises successful restoration on standalone Redis. I skipped condition inversion because the execution policy lacked explicit permission to test a disposable copy.

### Verdict

**Request changes** — Resolve the three paths that can leave a live entry permanently absent from directory listings.
