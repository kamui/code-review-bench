## Standards

No documented violations found under `.github/pull_request_template.md`.

- **Possible Data Clumps** (judgment call) — `weed/filer/redis2/universal_redis_store.go:208,237` passes `dirListKey, path, fileName` together. The test at `universal_redis_store_test.go:112` reconstructs the same relationship with `store.getKey(genDirectoryListKey(string(dir))), path, "recreated"`. Callers can supply a filename that differs from the path checked by `EXISTS`. Derive the member name from `path` inside the helper.
- **Possible Duplicated Code** (judgment call) — `weed/filer/redis2/universal_redis_store_test.go:95–101,114–120,136–142` repeats paired assertions such as `len(names) != 1 || names[0] != "alive"` and `len(members) != 1 || members[0] != "alive"`. Each case repeats the checks for listed names and index contents. Use a shared slice assertion and preserve the order of reads because listing mutates the index.

## Spec

**High — A failed restore can hide a recreated entry indefinitely.** `weed/filer/redis2/universal_redis_store.go:238–250` conflicts with “Restore the member when the value is present again after the removal” and “a failed repair is retried on the next listing and must not fail the listing itself.” A concurrent insert can succeed while the old member still exists, making its `ZAddNX` a no-op. If cleanup then removes the member and the restoring `ZAddNX` fails, future listings cannot discover the live value to retry. Losing the `ZREM` reply after Redis applies it has the same effect because the helper returns early. `UpdateEntry` only writes the value.

The offline `go test -count=1 ./weed/filer/redis2` run passed. The live Redis tests skipped because Redis was unavailable.

**Standards** — 2 judgment calls, chiefly the risk of mismatched path and filename arguments. **Spec** — 1 finding, a failed restore can leave a live entry invisible to listings.
