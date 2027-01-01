django/db/backends/postgresql/base.py:L208: 🔴 bug: pool cached by `alias` only and `get_new_connection()` (L345-348) ignores `conn_params`, so a pool built before `settings_dict["NAME"]` is swapped keeps serving the old DB (checked offline: `connection.pool.kwargs["dbname"]` stays the old name). Any query before `create_test_db()` (e.g. in `AppConfig.ready()`) → migrate/flush/tests run against the real database; same in `setup_worker_connection()` (worker hits parent DB, not its clone). Call `close_pool()` wherever NAME is swapped (`create_test_db`, `setup_worker_connection`), or rebuild when stored `kwargs` != `get_connection_params()`.

django/db/backends/postgresql/base.py:L243-246: 🟡 risk: `close_pool()` reads `self.pool`, whose getter builds a `ConnectionPool` when none exists just to close it, and the `del` is unguarded → `KeyError` when two threads close at once. Use `pool = self._connection_pools.pop(self.alias, None)` then `pool.close()` if set.

django/db/backends/postgresql/base.py:L364: 🟡 risk: `ensure_timezone()` now closes the process-wide pool on every call, even with tz unchanged; another thread between `self.pool` and `open()`/`getconn()` (L345-348) gets `PoolClosed`. Close only when tz differs from the one the pool was configured with, and swap the pool under a lock.

django/db/backends/postgresql/base.py:L391-395: 🟡 risk: branch tests settings (`self.pool`) but returns via private `self.connection._pool`; connection opened before `"pool"` was enabled → `AttributeError: 'NoneType' object has no attribute 'putconn'`, and the `self.pool` getter can build a new pool mid-close. Store the pool used in `get_new_connection()` on the wrapper and `putconn()` to that.

django/db/backends/postgresql/base.py:L228-234: 🟡 risk: `**pool_options` containing `kwargs`, `open`, `configure` or `check` → raw `TypeError: got multiple values for keyword argument`; docs promise the dict is passed to `ConnectionPool`. Raise `ImproperlyConfigured` for reserved keys and list them in docs.

docs/ref/databases.txt:L270-271: 🟡 risk: says option "is ignored with `psycopg2`" but `get_connection_params()` (`postgresql/base.py` L290-292) raises `ImproperlyConfigured`; `test_connect_pool_setting_ignored_for_psycopg2` (`tests/backends/postgresql/tests.py` L349) asserts the raise. Change docs to "raises", rename test `..._not_supported_for_psycopg2`.

django/db/backends/postgresql/base.py:L200: ❓ q: class-level `_connection_pools` is inherited across `fork()`; a pool opened pre-fork (gunicorn `--preload` + import-time query, fork-mode parallel test workers) has no worker threads in the child and shares sockets with the parent. Handled somewhere, or to be documented?

docs/ref/databases.txt:L255-271: 🔵 nit: constraints undocumented: `CONN_MAX_AGE` must be `0` (else `ImproperlyConfigured`), `CONN_HEALTH_CHECKS` maps to pool `check`, and `check=` needs `psycopg-pool>=3.2`. Document all three.

tests/backends/postgresql/tests.py:L329-337: 🔵 nit: sets `in_atomic_block`/`closed_in_transaction` by hand, never exercises the real path. Add case: pooled connection, `close()` inside `atomic()`, next query raises `ProgrammingError`.

tests/backends/postgresql/tests.py:L248: 🔵 nit: local `connections = []` shadows imported `django.db.connections`. Rename to `pool_connections`.
