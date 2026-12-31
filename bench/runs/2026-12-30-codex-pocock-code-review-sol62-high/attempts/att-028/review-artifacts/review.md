## Standards

No documented standard violations found. Both findings are judgment calls.

- **Possible Data Clumps** — `weed/filer/redis2/universal_redis_store.go:208,237` passes `dirListKey, path, fileName` together. The test at `weed/filer/redis2/universal_redis_store_test.go:112` supplies both `path` and `"recreated"` independently. A mismatch could remove one member and check another entry. Derive the member name from `path` inside the helper.

- **Possible Duplicated Code** — `weed/filer/redis2/universal_redis_store_test.go:95–101,114–120` repeats `len(names) != 1 || names[0] != "alive"` and `len(members) != 1 || members[0] != "alive"` with `"recreated"` substituted in the second test. A shared assertion helper could compare each result with the expected names while preserving the order of reads.

## Spec

**Listing cancellation can hide a recreated entry** — `weed/filer/redis2/universal_redis_store.go:245–250`. The second commit requires “Restore the member when the value is present again after the removal.” If `InsertEntry` recreates the value before `ZREM`, its `ZAddNX` sees the old member and does nothing. If the listing context expires just after `ZREM` succeeds, `EXISTS` and the fallback `ZAddNX` both use the canceled context. Future listings cannot retry the repair because the member is gone, and `UpdateEntry` only writes the value. Use a bounded context independent of listing cancellation for the post-removal check and restoration.

The offline `go test -count=1 -v ./weed/filer/redis2` run passed with all live Redis cases skipped.

Standards — 2 findings, the main concern is mismatched entry identifiers. Spec — 1 finding, cancellation can leave a live entry absent from listings.
