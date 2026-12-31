`django/db/backends/postgresql/base.py:L101`: 🔴 bug: `assume_role` + `pool` breaks. `ops.compose_sql()` opens a cursor on the Django wrapper, not the raw `connection` being configured, so the pool's `configure` callback re-enters `connect()` from a worker thread (reproduced with mocks). Compose with `connection` itself (e.g. psycopg `sql.SQL("SET ROLE {}").format(sql.Literal(role_name))` for pooled connections) and add a pool + `assume_role` test.

`django/db/backends/postgresql/base.py:L208-241`: 🔴 bug: pool is cached by `alias` only, with `dbname` frozen at creation. `create_test_db()` and `set_as_test_mirror()` change `NAME` without `close_pool()`, so a query before test setup leaves tests running against the real database. The `_nodb_cursor()` fallback (same alias, different `NAME`) can also seed this cache. Close the pool whenever `NAME` changes (or include the connection params in the cache key), and don't pool the fallback wrapper.

`django/db/backends/postgresql/creation.py:L90`: 🟡 risk: only this alias's pool is closed before `DROP DATABASE`. A `TEST["MIRROR"]` alias has its own pool whose idle connections stay on the test DB, so teardown can fail with "database is being accessed by other users". Close every pool pointing at `test_database_name`.

`django/db/backends/postgresql/base.py:L243-246`: 🟡 risk: `close_pool()` reads `self.pool`, which builds a pool when none exists. Every `ensure_timezone()`/test-DB teardown can construct one just to discard it, or raise `ImproperlyConfigured`. Use `pool = self._connection_pools.pop(self.alias, None)` and close it if present.

`docs/ref/databases.txt:L271`: 🟡 risk: docs say `"pool"` is ignored with `psycopg2`, but `get_connection_params()` raises `ImproperlyConfigured`. Say it requires psycopg 3, and note that `CONN_MAX_AGE` must be `0`.

`django/db/backends/postgresql/base.py:L228-234`: 🔵 nit: a `"pool"` dict containing `kwargs`, `open`, `configure` or `check` raises a bare `TypeError` (duplicate keyword), though the docs say the dict goes to `ConnectionPool`. Reject these keys with `ImproperlyConfigured`, or document them as reserved.
