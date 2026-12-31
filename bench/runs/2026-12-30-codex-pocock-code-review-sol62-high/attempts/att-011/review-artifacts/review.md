## Standards

No documented-standard violations found. The regression tests and focused production change follow the checklist in `.github/pull_request_template.md`.

**Possible Duplicated Code** (judgement call) — `weed/filer/redis2/universal_redis_store_test.go:95` repeats `if names := listNames(t, store, dir); len(names) != 1 || names[0] != "alive"` at line 118 with `"recreated"`, alongside matching index checks. A shared slice assertion could cover the single-name and empty cases while preserving each test’s check order.

## Spec

**High — Replica lag can hide a live entry.** `weed/filer/redis2/universal_redis_store.go:245` — “Restore the member when the value is present again after the removal.” With replica reads enabled in `redis_cluster2`, both `GET` and `EXISTS` can miss a recent insert while `ZREM` removes its member on the primary. Once the replica catches up, listings still omit the entry because they enumerate only indexed names. Check existence on the primary or skip destructive cleanup when reads can go to replicas.

**High — A failed repair can permanently remove a recreated entry from listings.** `weed/filer/redis2/universal_redis_store.go:238` — “a failed repair is retried on the next listing” and “Restore the member when the value is present again after the removal.” If an insert completes after `FindEntry` misses and Redis applies `ZREM` but loses the reply, the early return skips restoration. A failed `ZAddNX` at line 250 has the same effect. The next listing has no member to retry, and `UpdateEntry` only writes the value. Recheck existence after ambiguous removal errors and provide a retry path for failed restoration independent of directory enumeration.

The requested deletion, TTL, prefix and test-gating cases are present. I found no scope creep. The Go toolchain failed to start offline, and live Redis was unavailable, so I reviewed the tests statically.

**Summary** — Standards: 1 finding, possible Duplicated Code in test assertions. Spec: 2 high-severity findings, both risking persistent loss of listing visibility for live entries.
