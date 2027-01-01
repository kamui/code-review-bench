Tests not run: no PostgreSQL server provisioned, live DB tests unavailable.

django/db/backends/postgresql/base.py:L246: 🟡 risk: `del self._connection_pools[self.alias]` raises `KeyError` if two threads call `close_pool()` concurrently. Both pass `if self.pool`, second `del` fails. Use `self._connection_pools.pop(self.alias, None)`.

django/db/backends/postgresql/base.py:L364: 🟡 risk: `ensure_timezone()` calls `close_pool()` before the `self.connection is None` guard. `setting_changed` handler (`django/test/signals.py:82`) calls it for every initialized connection, so any TIME_ZONE/USE_TZ change tears down the alias's shared pool. If no pool exists yet, `self.pool` builds a `ConnectionPool` only to close it. Guard on pool existence without constructing one.

django/db/backends/postgresql/base.py:L395: ❓ q: `self.connection._pool.putconn(self.connection)` assumes the live connection came from the pool. If `OPTIONS["pool"]` is enabled on a connection opened directly, this raises `AttributeError`. Reachable? If yes, fall back to `self.connection.close()` when `_pool` is missing.

django/db/backends/postgresql/base.py:L383: 🔵 nit: pool path ignores `_configure_connection` return value (psycopg_pool discards configure result), so `commit_role or commit_tz` is dead there. Drop the return or comment it.

django/db/backends/postgresql/base.py:L362: 🔵 nit: method `ensure_timezone` shares name with module helper at L89; body calls the helper and reads like recursion. Rename helper to `_set_timezone`.
