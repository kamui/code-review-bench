## Standards

No documented violations found. Both findings are judgment calls.

- **Possible Duplicated Code** [universal_redis_store_test.go:95–101, 114–120, 136–142](weed/filer/redis2/universal_redis_store_test.go:95) — Each test pairs `if names := listNames(t, store, dir)` with `if members := indexMembers(t, store, dir)`. All three tests repeat the expected contents for the listing and the index. Extract a helper that checks both against one expected list and keeps the two failure messages distinct.

- **Possible Duplicated Code** [universal_redis_store_test.go:76, 112](weed/filer/redis2/universal_redis_store_test.go:76) — Both sites use `store.getKey(genDirectoryListKey(string(dir)))`. Both test sites must agree on how to apply the prefix to the directory index key. Use a shared test helper to construct the key.

## Spec

- **P1 · Listing cancellation can hide a recreated entry** [universal_redis_store.go:238–250](weed/filer/redis2/universal_redis_store.go:238) — “Restore the member when the value is present again after the removal.” If an insert completes before `ZREM` and the caller cancels the listing just after removal, `EXISTS` and `ZAddNX` both use the canceled context. Later listings skip the live value indefinitely because its name is gone, and `UpdateEntry` only writes the value. Give the repair a bounded context independent of listing cancellation once removal starts.

- **P2 · A lost `ZREM` reply bypasses restoration** [universal_redis_store.go:238–239](weed/filer/redis2/universal_redis_store.go:238) — “A failed repair is retried on the next listing and must not fail the listing itself.” If Redis removes the member after a concurrent insert completes but the reply times out, the helper returns before checking the value. The next listing has no member to retry. Run the existence check and conditional restoration even when the removal result is uncertain.

- **P1 · Replica lag can permanently hide a live entry** [universal_redis_store.go:245–247](weed/filer/redis2/universal_redis_store.go:245) — “Restore the member when the value is present again after the removal.” With `redis_cluster2` replica reads enabled, the directory index can reflect a completed insert while the value’s replica still lags. Both `GET` and `EXISTS` can report absence, so cleanup removes the name on the primary and skips restoration. Once replication catches up, the value remains accessible by path but absent from listings. Route the post-removal `EXISTS` to the value key’s primary and cover a stale replica miss with a live primary in a regression test.

**Standards** — 2 findings, chiefly repeated listing and index assertions. **Spec** — 3 findings, worst P1 for persistent loss of live entries from listings after cancellation or replica lag.
