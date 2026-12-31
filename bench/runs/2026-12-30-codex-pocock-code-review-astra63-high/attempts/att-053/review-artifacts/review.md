## Standards

- **Unit test coverage gap** — `weed/filer/redis2/universal_redis_store_test.go:19–21, 106–121`. `.github/pull_request_template.md:13` asks for unit tests “if possible.” All three tests call `newTestStore`, which skips them unless `RUN_REDIS_TESTS=1`. Ordinary test runs therefore never exercise the recreated-entry check. Use a test client that embeds `redis.UniversalClient` and implements `ZRem`, `Exists`, and `ZAddNX` for that case. Keep the real Redis TTL test opt-in.

- **Possible Data Clumps** (judgment call) — `weed/filer/redis2/universal_redis_store.go:208, 237` and `universal_redis_store_test.go:109–112`. `removeOrphanedDirectoryListMember(ctx, dirListKey, path, fileName)` accepts three representations of one entry. The test supplies `"recreated"` twice. A mismatch could check one value while removing another member. Consider deriving the directory key and member from `path.DirAndName()` inside the helper.

- **Possible Duplicated Code** (judgment call) — `weed/filer/redis2/universal_redis_store_test.go:95–101, 114–120, 136–142`. The tests repeat checks such as `len(names) != 1 || names[0] != "alive"` and `len(members) != 1 || members[0] != "alive"`, along with separate failure messages. A small slice assertion helper could share the comparisons and diagnostics while preserving the order of operations.

## Spec

- **High — Replica lag can permanently hide a live entry.** `weed/filer/redis2/universal_redis_store.go:245–247`. The head commit says “Restore the member when the value is present again after the removal.” With cluster replica reads enabled (`redis_cluster_store.go:53–54`), the index shard can show the new member before the value shard’s replica sees its `SET`. Both `GET` and `EXISTS` can miss, leaving the primary’s `ZREM` in effect even after replication catches up. Verify absence on the value key’s primary or skip cleanup when an authoritative read is unavailable.

- **High — A failed repair can leave a recreated entry unlisted.** `weed/filer/redis2/universal_redis_store.go:238–250`. The PR says “a failed repair is retried on the next listing and must not fail the listing itself.” A concurrent insert’s `ZAddNX` can find the old member still present. If Redis then applies `ZREM` but the client loses the reply and returns an error, the helper exits before checking the value. A failed restore at line 250 is also ignored. Future listings have no member to retry. Recheck the value even when the removal outcome is uncertain. Use a bounded recovery context and retry failed restores independently of listings.

- **High — An in-flight overwrite can recreate the value after the check.** `weed/filer/redis2/universal_redis_store.go:246–247`. The head commit notes “UpdateEntry does not re-add it, so the loss persisted.” `Filer.CreateEntry` can read the old entry (`weed/filer/filer.go:240–243`), then eviction and listing cleanup can finish before the overwrite at line 277. `UpdateEntry` writes only the value, so the overwrite succeeds but stays invisible to listings. Have updates ensure index membership using the same rules as inserts.

The requested orphan and TTL tests are present, including both prefix cases for explicit deletion. No unrelated changes were found. `go test -count=1 -v ./weed/filer/redis2` passed offline, but all four live Redis cases skipped, so the behavior was reviewed from source.

**Summary** — Standards: 3 findings, chiefly the lack of default unit coverage. Spec: 3 high-severity findings, each of which can leave a live entry invisible to future listings.
