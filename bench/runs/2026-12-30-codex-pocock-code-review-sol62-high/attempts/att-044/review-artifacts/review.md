## Standards

No documented violations found. Both findings are judgment calls.

- `weed/filer/redis2/universal_redis_store.go:237` **Possible Data Clumps** — `removeOrphanedDirectoryListMember(ctx context.Context, dirListKey string, path util.FullPath, fileName string)` accepts three representations of one entry. A mismatched call could remove one member while checking another value. Derive the name and directory key from `path`, or bundle the values to retain the precomputed key.

- `weed/filer/redis2/universal_redis_store_test.go:76` **Possible Duplicated Code** — Both `indexMembers` and the recreation test at line 112 build `store.getKey(genDirectoryListKey(string(dir)))`. Both callers need to track how the store prefixes directory keys. Extract the prefixed directory key calculation into a store method.

## Spec

- `weed/filer/redis2/universal_redis_store.go:238` **High — A failed repair can permanently hide a recreated entry.** The second commit requires “Restore the member when the value is present again after the removal.” If a concurrent insert finds the old member, its `ZAddNX` does nothing. If Redis then applies `ZREM` but the reply times out, the helper returns before checking `EXISTS`. A failed `ZAddNX` at line 250 has the same effect. Future listings cannot retry because the name is gone from the index. Recheck the value after ambiguous removal errors and arrange a retry for failed restores that can run independently of directory listings.

- `weed/filer/redis2/universal_redis_store.go:245` **Medium — Restoration can reintroduce an orphan.** The second commit requires “Restore the member when the value is present again after the removal.” If `DeleteEntry` deletes the value and removes the member between a positive `EXISTS` and `ZAddNX`, the helper adds the deleted name back. An `EXISTS` error also triggers `ZAddNX` even for a missing value. The next listing must process the orphan again. Document the best-effort behavior and add tests for deletion during restoration and a failed existence check.

The offline `go test -count=1 ./weed/filer/redis2` run passed. All new tests skipped because they require live Redis.

**Standards** — 2 findings, worst is the risk of mismatched cleanup arguments. **Spec** — 2 findings, worst is permanent loss of listing visibility for a recreated entry.
