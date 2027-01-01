django/db/backends/postgresql/base.py:L98-104: 🔴 bug: `ensure_role()` builds SQL via `ops.compose_sql()` → `mogrify()` → `ops.connection.cursor()` on the Django wrapper, not the raw `connection`. As pool `configure` callback (worker thread, wrapper still unconnected) this re-enters `connect()` → `pool.getconn()`; `pool` + `assume_role` never gets a connection, ends in `PoolTimeout`. Mogrify on the raw psycopg `connection` (e.g. `ClientCursor(connection).mogrify(...)`), no wrapper access. Add a pooled `assume_role` test (`test_connect_role` only runs via `no_pool_connection()`).

django/db/backends/postgresql/base.py:L208-241: 🔴 bug: pool keyed by alias only, never invalidated when `settings_dict` differs. `_nodb_cursor()` fallback (L529-535) creates a wrapper with `alias=self.alias` and another `NAME`, so it registers `_connection_pools[alias]` for that DB; after `create_test_db()` swaps `NAME` to the test DB, `self.pool` still returns the stale pool → migrations/tests/flush hit the non-test database. Bypass the pool in the fallback wrapper (`OPTIONS["pool"] = False`) and drop/rebuild the alias pool whenever `settings_dict["NAME"]` changes.

django/db/backends/postgresql/creation.py:L89-91: ❓ q: `close_pool()` added for clone/destroy only. `setup_worker_connection()` (base/creation.py L383-384) rewrites `NAME` per parallel worker but keeps the pool; a forked worker inherits parent's `_connection_pools[alias]` (parent DB, sockets shared, pool threads dead). Is parallel + `pool` covered, or does this need a `setup_worker_connection()` override that closes/discards the pool?

django/db/backends/postgresql/base.py:L362-408: 🟡 risk: `ensure_role()` method removed and `init_connection_state()` no longer calls `self.ensure_timezone()`/`self.ensure_role()`; subclassed backends overriding either are silently skipped. Keep both as overridable `DatabaseWrapper` methods and have `_configure_connection()` dispatch through them.

django/db/backends/postgresql/base.py:L243-246: 🟡 risk: `close_pool()` reads `self.pool` three times: with no pool registered it constructs one (running `get_connection_params()`) just to close it, and concurrent callers hit `KeyError` on `del`. `pool = self._connection_pools.pop(self.alias, None)`, then `pool.close()` if set.

django/db/backends/postgresql/base.py:L228-234: 🟡 risk: `check=`/`ConnectionPool.check_connection` need psycopg-pool ≥ 3.2; only `tests/requirements/postgres.txt` pins it. Older psycopg-pool fails at first connect with bare `TypeError`/`AttributeError`. Check the version in `pool` and raise `ImproperlyConfigured`; state the minimum in docs/ref/databases.txt L270.

docs/ref/databases.txt:L270-271: 🟡 risk: docs say `pool` "is ignored with ``psycopg2``"; `get_connection_params()` (base.py L290-292) raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")`. Document the error; rename `test_connect_pool_setting_ignored_for_psycopg2` (tests/backends/postgresql/tests.py L349), which asserts the raise.

django/db/backends/postgresql/base.py:L228-234: 🔵 nit: `**pool_options` containing `kwargs`, `open`, `configure` or `check` dies with "got multiple values for keyword argument" `TypeError`. Reject reserved keys with `ImproperlyConfigured` and list them in the docs.

django/db/backends/postgresql/base.py:L217-222: 🔵 nit: with psycopg2 + `pool` and no psycopg_pool installed, `_cursor()` → `close_if_health_check_failed()` → `self.pool` raises "Did you install psycopg[pool]?" before the psycopg >= 3 message in `get_connection_params()`. Check `is_psycopg3` first inside `pool`.

tests/backends/postgresql/tests.py:L248: 🔵 nit: local `connections = []` shadows the imported `django.db.connections`. Rename to `pooled_connections`.

django/db/backends/postgresql/base.py:L236: 🔵 nit: comment typo "during it's init". "its".
