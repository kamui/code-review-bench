weed/filer/redis2/universal_redis_store.go:L245: 🔴 bug: on `redis_cluster2` with `routeByLatency` or `useReadOnly`, `Exists` and the earlier `GET` can both hit a lagging replica. A just-inserted entry then reads as absent twice, the `ZRem` sticks, and the live file stays out of listings. Run the recheck on the value key's master (`ClusterClient.MasterForKey`).

weed/filer/redis2/universal_redis_store.go:L238-250: 🟡 risk: `UpdateEntry` only calls `doInsertEntry`, so it never re-adds a removed member. If a TTL key expires after the filer's `FindEntry` and a listing runs before the update's `SET`, the entry is live but unlisted (previously the retained member made it reappear). Have `UpdateEntry` add the member too, e.g. `return store.InsertEntry(ctx, entry)`.

weed/filer/redis2/universal_redis_store.go:L238-250: 🟡 risk: remove and restore share the listing's `ctx`, so a client cancel after `ZRem` fails both `Exists` and `ZAddNX`; a concurrently recreated entry stays unlisted, and no later listing can repair it. A `ZRem` that applied but timed out on reply also returns early. Use `context.WithoutCancel(ctx)`, run the recheck even when `ZRem` errors, and log a failed `ZAddNX`.

Found by reading the code (including go-redis v9.21.0 read routing). Not reproduced: no Redis server available.
