django/db/backends/postgresql/base.py:L101: 🔴 bug: `ensure_role()` deadlocks when `pool` + `assume_role` are both set. `ops.compose_sql()` calls `mogrify(..., self.connection)`, which opens a cursor on the Django wrapper. Inside the pool's `configure` callback that means a pool worker calls `pool.getconn()` and waits on itself, so all workers block and every connect ends in `PoolTimeout`. Compose against the raw `connection` passed in (e.g. `mogrify(sql, params, connection)`), and add a pool + `assume_role` test.

django/db/backends/postgresql/base.py:L208-241: 🔴 bug: pool is cached by `alias` only, so it keeps the old `dbname` after `create_test_db()` changes `settings_dict["NAME"]`. Any query before DB setup (import-time `connection.features.is_postgresql_15`, `AppConfig.ready()`) opens the pool on the real DB; `connection.close()` only returns the conn, then test migrations and flushes run against the real DB. Call `close_pool()` wherever `NAME` changes (`create_test_db()`, `setup_worker_connection()`, `set_as_test_mirror()`, teardown), or include the connection params in the cache key.

django/db/backends/postgresql/base.py:L529-535: 🔴 bug: `_nodb_cursor()` fallback builds `conn` with `alias=self.alias` and `pool` still on, so it registers a pool for the real DB under `"default"`. When the `postgres` DB is unreachable, `create_test_db()` then reuses that pool and migrates the real DB instead of the test one. `conn.close()` no longer disconnects. Strip `pool` from the fallback's `OPTIONS` (copy the dict, don't mutate it).

django/db/backends/postgresql/base.py:L200: 🟡 risk: `_connection_pools` survives `fork()`. If the parent opened the pool (gunicorn `--preload`, Celery prefork), children inherit the same idle sockets and zero live worker threads: shared connections get corrupted, and once idle ones run out `getconn()` times out. Reset the dict in the child via `os.register_at_fork(after_in_child=...)`, or key it by PID.

django/db/backends/postgresql/base.py:L376-381: 🟡 risk: module-level `ensure_timezone()`/`ensure_role()` replace the method calls, and `DatabaseWrapper.ensure_role()` is gone. Third-party backends overriding either method silently stop being called on connect, even without pooling. Keep both as overridable methods that take the raw connection, and call them through `self`.

django/db/backends/postgresql/base.py:L205: 🟡 risk: `"pool": {}` is falsy, so pooling is silently off, though docs say a dict is passed to `ConnectionPool`. Disable only on `None`/`False`, here and in `get_connection_params()` L291.

django/db/backends/postgresql/base.py:L348: 🟡 risk: a thread that exits without `connection.close()` never returns its conn, so the pool slot is lost for good. Without a pool, GC closed the socket. With `"pool": True` (max 4), four such threads exhaust the pool and everything after hits `PoolTimeout`. Document that user-managed threads must call `connection.close()`.

docs/ref/databases.txt:L270-271: 🔴 bug: docs say `pool` "is ignored with `psycopg2`", but `get_connection_params()` raises `ImproperlyConfigured`. Say it requires psycopg 3 and raises otherwise.

docs/ref/databases.txt:L255-271: 🟡 risk: docs omit three constraints: nonzero `CONN_MAX_AGE` raises; stale conns are only filtered when `CONN_HEALTH_CHECKS` is `True` (default `False`); `check=` needs `psycopg-pool` >= 3.2 (older raises `TypeError`). Document all three, and fix the "only returns healthy connections" comment at `django/db/backends/postgresql/base.py` L503.

tests/backends/postgresql/tests.py:L349: 🔵 nit: `test_connect_pool_setting_ignored_for_psycopg2` asserts an error, not that the setting is ignored. Rename to `test_connect_pool_requires_psycopg3`.
