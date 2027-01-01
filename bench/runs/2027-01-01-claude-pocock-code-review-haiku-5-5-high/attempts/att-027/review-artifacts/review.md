# Code review: `main...review-head`

Scope: `weed/filer/redis2/universal_redis_store.go` (+17) and new `weed/filer/redis2/universal_redis_store_test.go` (+143). Commits: `9f9962800`, `6c8fde664`. Fixed point: `main` (merge-base `db5a086d0`). Spec source: the pull request body (no originating issue). Neither reviewer executed tests (no Redis server available).

## Standards

**Documented standards:** none apply. The repository has no CONTRIBUTING, CODING_STANDARDS, AGENTS, CLAUDE or `.editorconfig` file, and `weed/filer/redis2/` contains only `.go` files. The PR template is not a coding standard. **Hard violations: none.** Findings below are judgement calls against the smell baseline.

1. **Mysterious Name** (judgement call), `universal_redis_store.go:237`: `removeOrphanedDirectoryListMember` is named as a removal, but it also re-adds the member (`ZAddNX` at line 250) when the value has reappeared. The name hides half of the behaviour.
   - Fix: rename to something like `removeListMemberUnlessRecreated`, or move the re-add out so the name matches.

2. **Data Clumps / key-prefix asymmetry** (judgement call), `universal_redis_store.go:237`: the signature `(ctx, dirListKey string, path util.FullPath, fileName string)` carries `path` and `fileName` as the same datum (`path` is `dir + fileName`). It takes an already-prefixed `dirListKey` but applies `store.getKey` itself to the value key, which breaks the file's convention where `DeleteEntry`, `DeleteFolderChildren` and `InsertEntry` take unprefixed paths and call `getKey` internally. The call site (line 208) and the test call (`universal_redis_store_test.go:112`) both expose this.
   - Fix: `removeOrphanedDirectoryListMember(ctx, dirPath util.FullPath, fileName string)`, deriving `dirListKey` and `path` inside.

3. **Inconsistent error handling** (judgement call), `universal_redis_store.go:238-239` and `:250`: the `ZRem` and `ZAddNX` errors are discarded without logging, while the caller logs errors at `glog.V(0)` (line 206). The `Exists` error path (line 246, `err == nil && exists == 0`) also falls through to re-add the member when the check itself fails, and that choice is not stated anywhere. The repo tolerates ignored errors elsewhere (`store.Client.Del` in `DeleteFolderChildren`), but the decision is worth making explicit.
   - Fix: log the errors at `glog.V(0)` as the sibling branch does, and comment the intended behaviour when `Exists` fails.

4. **Mysterious Name, test helper** (judgement call), `universal_redis_store_test.go:16`: `newTestStore(t, keyPrefix)` also allocates a unique timestamped directory and registers its cleanup.
   - Fix: rename to `newTestStoreAndDir`, or split into `newTestStore` and `newTestDir`.

5. **Duplicated Code, test assertions** (judgement call, nit), `universal_redis_store_test.go:95`, `:99`, `:114`, `:118`, `:136`, `:140`: the `len(x) != N || x[0] != "..."` check followed by `t.Fatalf` repeats six times.
   - Fix: extract a `requireNames(t, got []string, want ...string)` helper.

**Checked, nothing found:** Feature Envy, Middle Man, Shotgun Surgery, Divergent Change, Speculative Generality (the `keyPrefix` loop covers a real need), Repeated Switches, Message Chains, Refused Bequest, and Primitive Obsession beyond item 2.

## Spec

Requirements used (from the PR body, the only statement of intent): R1 remove the orphaned index member in the not-found branch using the same `dirListKey` as the expiry branch; R2 use the already-prefixed key so it works with and without `keyPrefix`; R3 discard the removal result and trigger only on `err == filer_pb.ErrNotFound`; R4 the fix is "one line", with no change to physical TTL or redis3; R5 tests for orphan removal (with and without prefix) and TTL-expired removal, gated on `RUN_REDIS_TESTS=1`.

**Met:** R2 (the prefixed `dirListKey` is passed through), R3 (result discarded, identity trigger), R5 (both required tests exist, with prefix variants, the env gate, unique directories and cleanup), and the "no redis3 change" and "no TTL change" parts of R4.

**(a) Requirements missing or partial**

1. **R4 partial**, `universal_redis_store.go:237`. Spec: "Minimal change: the PR says the fix is one line." The head adds a 15-line helper with an `EXISTS` check and a conditional re-add.
   - Fix: either drop commit `6c8fde664` and keep the one-line `ZREM`, or update the PR body to withdraw the one-line claim and document the restore.

2. **R1 partial**, `universal_redis_store.go:250`. Spec: "remove that member from the per-directory ZSET, using the same `dirListKey` the expiry branch uses." The member is removed only if the post-`ZREM` `EXISTS` finds the value absent; if the value is present, the member is re-added (`ZAddNX`).
   - Fix: if the restore stays, record that R1 is conditional on the value still being absent after the `ZREM`.

**(b) Behaviour not asked for (scope creep)**

3. **The restore step (commit `6c8fde664`) is not in the PR body**, `universal_redis_store.go:242-250`. Its commit message describes a real race: a concurrent `InsertEntry` writes the value, its `ZAddNX` is a no-op because the member is still present, and the listing then `ZREM`s the member. Without the restore, a live entry stays missing from `LIST` because `UpdateEntry` does not re-add the member. The PR's premise, "a member cannot legitimately outlive a missing value", does not hold under that race, and the body does not mention it.
   - Fix: keep the restore if the race is accepted, and add it to the PR body as an explicit deviation from "one line", with the race described.

4. **Extra test for the restore branch**, `universal_redis_store_test.go:106` (`TestRemoveOrphanedDirectoryListMemberKeepsRecreatedEntry`). R5 lists only orphan removal and TTL-expired removal; this test covers the restore path.
   - Fix: keep it alongside the restore and list it in the PR body's testing section.

**(c) Implemented, but looks wrong**

5. **Residual non-atomic window in the restore**, `universal_redis_store.go:245-250`. The `ZREM`, `EXISTS` and `ZAddNX` sequence is not atomic. If a `DeleteEntry` (DEL value, then ZREM) runs between an `EXISTS` that returns 1 and the `ZAddNX`, the `ZAddNX` re-adds a member whose value is gone. The orphan returns, but the next listing removes it again, so the effect is self-healing. The spec's invariant ("a member whose value is absent has had its value deleted or expired") is briefly violated. The commit message already notes that a Lua script or MULTI is unavailable across slots, so this is a known limit.
   - Failure scenario: `ZREM` → `EXISTS`=1 → `DeleteEntry` (DEL value; ZREM no-op) → `ZAddNX` re-adds the member → orphan until the next listing.
   - Severity: low. Fix: document it in the PR body, or accept it explicitly.

---

**Summary:** Standards: 5 findings (0 hard violations, 5 judgement calls); worst is #3, the undocumented error-handling choice. Spec: 5 findings (a: 2, b: 2, c: 1); worst is #3, the restore step that the PR body does not describe.
