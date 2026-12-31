## Standards

No documented standards violations found. The change stays focused and includes integration tests, consistent with `.github/pull_request_template.md`.

**Possible Data Clumps (low priority)** — `weed/filer/redis2/universal_redis_store.go:237` passes `dirListKey string, path util.FullPath, fileName string` together. The caller must keep all three arguments consistent. A mismatch could remove one member while checking a different value. Consider accepting just `path` alongside `ctx` and using `path.DirAndName()` to derive the name and prefixed directory key, as `DeleteEntry` does.

## Spec

**P1 — Verify the value on the primary before leaving a name unindexed.** `weed/filer/redis2/universal_redis_store.go:245–247` · “Restore the member when the value is present again after the removal.” With replica reads enabled in `redis_cluster_store.go:40–41,53–54`, both `GET` and `EXISTS` can miss a recent `SET` while `ZREM` succeeds on the index primary. Once replication catches up, the live child still has no index member, so later listings omit it. Route the existence check to the value key’s primary or skip cleanup when a primary read cannot be guaranteed.

**P2 — Check for recreation after an ambiguous `ZREM` error.** `weed/filer/redis2/universal_redis_store.go:238–240` · The PR says “a failed repair is retried on the next listing and must not fail the listing itself.” If an insert recreates the child before `ZREM`, Redis can remove its name and then time out sending the reply. The early return skips restoration, and subsequent listings cannot retry because the name is already gone. Run the existence check and best-effort restoration even when the outcome of `ZREM` is uncertain.

**P3 — Clean up test values independently of the index.** `weed/filer/redis2/universal_redis_store_test.go:38–41` · “Each test works inside a uniquely named directory and cleans up after itself, so it is safe against a shared instance.” `DeleteFolderChildren` discovers keys through the index under test. If the recreation test loses the member, cleanup misses the non-expiring `recreated` value and leaves it in the shared Redis instance. Register `t.Cleanup` in `insertTestEntry` to delete each prefixed value key directly before the client closes.

No scope creep found. The offline `go test` run for `./weed/filer/redis2` passed, but all four Redis cases skipped because no server was available.

**Summary** — Standards had 1 finding (low, possible Data Clumps). Spec had 3 findings (worst P1, stale replica reads can hide live children indefinitely).
