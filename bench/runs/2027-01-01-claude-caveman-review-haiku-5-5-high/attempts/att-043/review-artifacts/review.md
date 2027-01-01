Orphan-removal fix correct. `ZREM` → `EXISTS` → `ZAddNX` ordering holds against concurrent insert.

`weed/filer/redis2/universal_redis_store.go:L250: 🟡 risk: EXISTS check and ZAddNX not atomic. Concurrent DeleteEntry (DEL value, ZREM member) landing between them re-adds member for deleted value. Self-heals next listing (GET nil → ZREM). Accept and note window in comment; cluster store can't MULTI across slots.`

`weed/filer/redis2/universal_redis_store.go:L245-250: ❓ q: Exists error falls through to ZAddNX, restoring member with value state unknown. Intended? If yes, comment it; if no, return on err.`

`weed/filer/redis2/universal_redis_store_test.go:L106: 🔵 nit: TestRemoveOrphanedDirectoryListMemberKeepsRecreatedEntry doesn't hit the race; calls helper sequentially with value present. Rename to reflect restore-when-present, or drop the name claim.`

`weed/filer/redis2/universal_redis_store_test.go:L128: 🔵 nit: fixed time.Sleep(1500ms) couples test to Redis expiry timing. Poll EXISTS until 0 with deadline.`
