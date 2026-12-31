django/db/backends/base/base.py:L274-277: 🔴 bug: affects every backend, not just pools: with `AUTOCOMMIT=False`, closing the connection inside the outermost `atomic()` leaves `in_atomic_block` and `closed_in_transaction` both True after `Atomic.__exit__` (it only sets `connection.connection = None`). Every later query then raises `ProgrammingError`, because `connect()`, which resets those flags, is never reached. Reproduced on SQLite; `main` reconnects fine. Set `in_atomic_block = False` in the closed branch of the autocommit-disabled exit in `Atomic.__exit__`, and add a regression test.

django/db/backends/postgresql/base.py:L208-241: 🔴 bug: pool is cached by alias only, so changing `settings_dict["NAME"]` keeps the old database. If the pool is created before `create_test_db()` swaps `NAME` (query in `AppConfig.ready()`, or the `_nodb_cursor` fallback), `migrate` and tests run against the real database. Reproduced with a stub connection: `NAME` was `test_prod`, connection went to `prod`. `setup_worker_connection()` has the same hole. Call `close_pool()` wherever `NAME` changes (`create_test_db`, `setup_worker_connection`, `set_as_test_mirror`), or include the connection params in the pool key.

django/db/backends/postgresql/base.py:L101: 🔴 bug: `assume_role` + `pool` never connects. `ops.compose_sql()` calls `mogrify(..., self.connection)` on the Django wrapper, not the raw `connection`; on a pool worker that re-enters `ensure_connection()` and blocks in `getconn()` on the same pool until `PoolTimeout`. Reproduced with a stub connection. Compose with the raw connection: `mogrify("SET ROLE %s", [role_name], connection)`. Add a pool + `assume_role` test.

django/db/backends/postgresql/base.py:L529-535: 🟡 risk: fallback wrapper reuses `alias=self.alias`, so it goes through the pool. It registers a pool for the wrong `NAME` under the real alias, and the pool's default `min_size=4` opens extra sessions on the template DB, which makes `CREATE DATABASE ... TEMPLATE` fail in `_clone_test_db()`. Disable `pool` in the fallback wrapper's `OPTIONS` so it uses one direct connection.

django/db/backends/postgresql/base.py:L205: 🟡 risk: `"pool": {}` is falsy, so pooling is silently off although docs say a dict is passed to `ConnectionPool`. Test `pool_options is None or pool_options is False` here, and match it in `get_connection_params()`, `features.py`.

docs/ref/databases.txt:L270-271: 🟡 risk: docs say `pool` "is ignored with `psycopg2`", but `get_connection_params()` raises `ImproperlyConfigured`. Say the option requires psycopg 3 and errors on `psycopg2`.

docs/ref/databases.txt:L253-271: 🟡 risk: docs omit constraints users will hit: non-zero `CONN_MAX_AGE` raises `ImproperlyConfigured`; `CONN_HEALTH_CHECKS=False` (default) hands out dead pooled connections after a DB restart; `check=` needs `psycopg-pool` >= 3.2, older versions raise `TypeError`. Document all three.

django/db/backends/postgresql/base.py:L228-234: 🔵 nit: `kwargs`, `open`, `configure` or `check` in the user's `pool` dict raises a raw `TypeError: got multiple values for keyword argument`. Raise `ImproperlyConfigured` naming the reserved keys, and document them.

tests/backends/postgresql/tests.py:L349: 🔵 nit: `test_connect_pool_setting_ignored_for_psycopg2` asserts an error, not that the setting is ignored. Rename to `test_connect_pool_requires_psycopg3`.
