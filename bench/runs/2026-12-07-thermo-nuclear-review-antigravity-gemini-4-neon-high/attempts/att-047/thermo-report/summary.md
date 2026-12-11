# Thermo Nuclear Review — `django/django#17914`

**Scope:** `bcccea3ef31c777b73cba41a6255cd866bf87237..fad334e1a9b54ea1acb8cce02a25934c5acfe99f` ("Refs #33497 -- Added connection pool support for PostgreSQL.")

---

## Findings

### 1. `OPTIONS["assume_role"]` deadlocks and crashes when connection pooling is enabled

- **Priority:** High
- **Location:** `django/db/backends/postgresql/base.py:98-104`, `django/db/backends/postgresql/base.py:228-234`, `django/db/backends/postgresql/base.py:369-383`
- **Evidence:**
  1. `DatabaseWrapper.pool` (`django/db/backends/postgresql/base.py:228-234`) creates `ConnectionPool(..., configure=self._configure_connection, ...)`, passing the bound method of the first `DatabaseWrapper` instance as the pool's `configure` callback.
  2. When `psycopg_pool` opens a new physical connection inside its background worker threads (`ConnectionPool._connect()`), it invokes `self._configure_connection(connection)` with the raw `psycopg.Connection`.
  3. `_configure_connection()` (`django/db/backends/postgresql/base.py:380-381`) passes `self.ops` to `ensure_role(connection, self.ops, role_name)`, where `self.ops.connection` is the `DatabaseWrapper` instance (`self`), not the raw `psycopg.Connection`.
  4. `ensure_role()` (`django/db/backends/postgresql/base.py:98-104`) calls `ops.compose_sql("SET ROLE %s", [role_name])`. `DatabaseOperations.compose_sql()` (`django/db/backends/postgresql/operations.py:192-193`) delegates to `mogrify(sql, params, self.connection)`, and `mogrify()` (`django/db/backends/postgresql/psycopg_any.py:20-22`) executes `with connection.cursor() as cursor:`, calling `DatabaseWrapper.cursor()` on `self` from inside the pool worker thread.
  5. During initial pool startup, the requesting thread is blocked in `self.pool.getconn()` while `self.connection` is still `None`. Every pool worker executing `_configure_connection()` calls `self.cursor()` -> `self.ensure_connection()` -> `self.connect()` -> `self.pool.getconn()`, blocking on the very pool it is trying to populate. No connection can ever finish `_connect()` and enter the pool, so both the caller and the pool workers deadlock until `PoolTimeout`. (Verified locally against `psycopg_pool`: `connect()` fails with `psycopg_pool.PoolTimeout` and the pool worker logs `error connecting in 'pool-1': couldn't get a connection after ... sec`.)
  6. Even if `self.connection` were already non-`None` on `self`, calling `self.cursor()` from a pool worker thread fails `BaseDatabaseWrapper.validate_thread_sharing()` with `DatabaseError` because the pool worker thread differs from the thread that created `self` (and accesses `self.connection` concurrently across threads). Additionally, binding `configure=self._configure_connection` pins the first thread's `DatabaseWrapper` instance (and its `queries_log`, `execute_wrappers`, etc.) in memory for the lifetime of the pool even after that thread exits.
- **Impact:** Enabling connection pooling together with the existing `OPTIONS["assume_role"]` feature completely breaks database connectivity with a guaranteed deadlock (`PoolTimeout` after 30s by default) on every connection attempt. The existing `test_connect_role` test switched to `no_pool_connection()`, masking this regression.

### 2. Test database creation runs migrations, flushes, and tests against the production database when `_nodb_cursor()` falls back (and test DB teardown/lifecycle leaves pools open)

- **Priority:** High
- **Location:** `django/db/backends/postgresql/base.py:202-246`, `django/db/backends/postgresql/base.py:529-535`, `django/db/backends/postgresql/creation.py:57-61`, `django/db/backends/postgresql/creation.py:89-91`
- **Evidence:**
  1. `DatabaseWrapper.pool` (`django/db/backends/postgresql/base.py:204-206`) caches pools in the class-level `_connection_pools` dict keyed by `self.alias`, bypassing pooling only when `self.alias == NO_DB_ALIAS`.
  2. When the `'postgres'` maintenance database is inaccessible (e.g., restricted database roles or managed PostgreSQL services), `DatabaseWrapper._nodb_cursor()` (`django/db/backends/postgresql/base.py:524-541`) falls back to creating a temporary wrapper with `NAME` set to the first non-`'postgres'` database (typically the production/development database) and **`alias=self.alias`** (e.g. `"default"`, not `NO_DB_ALIAS`).
  3. During `BaseDatabaseCreation.create_test_db()` (`django/db/backends/base/creation.py:62-66`), `_create_test_db()` enters `self._nodb_cursor()`. When the fallback path runs, `conn.cursor()` instantiates and opens `DatabaseWrapper._connection_pools[self.alias]` with `connect_kwargs["dbname"]` pinned to the non-test/production database. `conn.close()` only returns the connection to that pool; the pool remains open and cached under `self.alias`.
  4. `create_test_db()` then calls `self.connection.close()` (not `close_pool()`) and updates `self.connection.settings_dict["NAME"] = test_database_name`. Because `self.alias` is already present in `_connection_pools`, every subsequent connection checked out for `migrate`, `flush` (`TRUNCATE ... CASCADE`), and test execution connects to the **production/non-test database** instead of `test_<db>`. (Verified locally: after `_create_test_db()` fallback and switching `settings_dict["NAME"]` to `"test_production_db"`, subsequent queries on `connection.cursor()` execute directly against `"production_db"`.) The same pool-target mismatch occurs if any code opened a connection on `self.connection` before `create_test_db()` ran.
  5. Two additional test-database pool lifecycle gaps exist in `django/db/backends/postgresql/creation.py`:
     - **Test mirrors / deduplicated aliases:** `teardown_databases()` (`django/test/utils.py:358-370`) calls `destroy_test_db()` only on the primary alias (`destroy=True`), so `_destroy_test_db()` (`creation.py:89-91`) only calls `close_pool()` on that primary alias. Any mirrored alias (`TEST: {"MIRROR": "default"}`) or deduplicated alias that opened a pool during tests retains `min_size` (default 4) live PostgreSQL connections to the test database, causing `DROP DATABASE` to fail with `database "..." is being accessed by other users`.
     - **`destroy_test_db(..., keepdb=True)`:** `BaseDatabaseCreation.destroy_test_db()` (`django/db/backends/base/creation.py:290-316`) skips `_destroy_test_db()` when `keepdb=True`, so `close_pool()` is never called even though `settings_dict["NAME"]` is restored to `old_database_name`, leaving `_connection_pools[self.alias]` connected to the test database.
- **Impact:** Running tests with pooling enabled when `'postgres'` DB access is unavailable (or after a pre-test connection) executes destructive test migrations, `TRUNCATE` flushes, and test queries directly against the live non-test/production database. In addition, test suites with mirrored database aliases fail during `DROP DATABASE` teardown, and `keepdb=True` leaves stale pools pointed at the test database.

### 3. `BaseDatabaseWrapper.ensure_connection()` permanently bricks connections across all backends after closing a connection inside an `atomic()` block with `AUTOCOMMIT=False`

- **Priority:** High
- **Location:** `django/db/backends/base/base.py:271-279`
- **Evidence:**
  1. The PR adds a check to `BaseDatabaseWrapper.ensure_connection()` (`django/db/backends/base/base.py:274-277`) affecting all database backends:
     ```python
     if self.in_atomic_block and self.closed_in_transaction:
         raise ProgrammingError(
             "Cannot open a new connection in an atomic block."
         )
     ```
  2. When autocommit is disabled (`DATABASES[...]["AUTOCOMMIT"] = False` or after `transaction.set_autocommit(False)`), entering `with transaction.atomic():` (`django/db/transaction.py:194-222`) sets `connection.in_atomic_block = True`, `connection.commit_on_exit = False`, and appends a savepoint ID to `connection.savepoint_ids`.
  3. If `connection.close()` is called inside the `atomic()` block, `BaseDatabaseWrapper.close()` (`django/db/backends/base/base.py:357-359`) sets `self.closed_in_transaction = True` and `self.needs_rollback = True`.
  4. On exiting the outermost `atomic()` block (`django/db/transaction.py:230-234, 309-313`), `savepoint_ids.pop()` does not clear `in_atomic_block`, and the `finally` block executes:
     ```python
     elif not connection.savepoint_ids and not connection.commit_on_exit:
         if connection.closed_in_transaction:
             connection.connection = None
         else:
             connection.in_atomic_block = False
     ```
     Because `closed_in_transaction` is `True`, `connection.connection` is set to `None` while `connection.in_atomic_block` remains `True` and `connection.closed_in_transaction` remains `True`.
  5. Before this PR, the next query called `ensure_connection()` -> `connect()`, which explicitly reset `self.in_atomic_block = False` and `self.closed_in_transaction = False` (`django/db/backends/base/base.py:241-250`) and transparently recovered the connection.
  6. With the new guard in `ensure_connection()`, `connect()` is never reached after exiting the `atomic()` block. Subsequent `cursor()` / ORM queries raise `ProgrammingError("Cannot open a new connection in an atomic block.")`, `close()` and `close_old_connections()` return immediately because `self.connection is None`, and `rollback()` / `set_autocommit(True)` raise `TransactionManagementError` because `in_atomic_block` is still `True`. (Verified locally with file-based SQLite: exiting `with transaction.atomic(): connection.close()` after `connection.set_autocommit(False)` leaves `connection=None, in_atomic_block=True, closed_in_transaction=True`, permanently failing all subsequent queries.)
- **Impact:** Breaks existing transaction recovery across all database backends (PostgreSQL with or without pooling, SQLite, MySQL, Oracle) whenever a connection is closed inside an `atomic()` block under `AUTOCOMMIT=False` (or manual `set_autocommit(False)`), permanently bricking that thread's `DatabaseWrapper` for all subsequent requests.

### 4. `close_pool()`, `pool`, `get_new_connection()`, and `_close()` have concurrency races (`PoolClosed` / `KeyError`) and trigger unintended pool creation or leaks

- **Priority:** Medium
- **Location:** `django/db/backends/postgresql/base.py:202-246`, `django/db/backends/postgresql/base.py:345-348`, `django/db/backends/postgresql/base.py:362-367`, `django/db/backends/postgresql/base.py:385-399`
- **Evidence:**
  1. **`close_pool()` creates a new pool when none exists and crashes on unconfigured/invalid settings:** `close_pool()` (`base.py:243-246`) evaluates `if self.pool:` rather than checking `self._connection_pools`. When `self.alias` is not in `_connection_pools` (e.g., before any query has run, on repeated `close_pool()` calls, or when `ensure_timezone()` runs via `setting_changed`), accessing `self.pool` runs the `CONN_MAX_AGE` check, imports `psycopg_pool`, calls `get_connection_params()`, and instantiates a brand-new `ConnectionPool` object just to immediately close and delete it. If `CONN_MAX_AGE != 0`, `NAME == ""`, or `psycopg_pool` is not installed, `close_pool()` / `ensure_timezone()` raises `ImproperlyConfigured` even though no pool exists (verified locally).
  2. **Race conditions in `close_pool()`, `pool`, and `get_new_connection()`:**
     - `close_pool()` calls `self.pool.close()` (which blocks up to 5 seconds waiting for worker threads to stop) *before* executing `del self._connection_pools[self.alias]`. Any other thread accessing `self.pool` during `close()` receives the closing/closed pool and fails with `psycopg_pool.PoolClosed`.
     - Two threads concurrently calling `close_pool()`, or a `close_pool()` deleting `self._connection_pools[self.alias]` between `self._connection_pools.setdefault(self.alias, pool)` (line 239) and `return self._connection_pools[self.alias]` (line 241), raise `KeyError`.
     - `get_new_connection()` (`base.py:345-348`) accesses `self.pool` three separate times (`if self.pool: self.pool.open(); connection = self.pool.getconn()`). If `close_pool()` runs between `open()` and `getconn()`, `getconn()` is invoked on a newly constructed, unopened pool and raises `PoolClosed("the pool ... is not open yet")`.
  3. **`_close()` checks `if self.pool:` instead of the connection's owning pool (`self.connection._pool`):**
     - After `close_pool()` removes `self.alias` from `_connection_pools` (for example, inside `ensure_timezone()` on `override_settings(TIME_ZONE=...)`), calling `self.close()` on an already-open connection evaluates `if self.pool:` (`base.py:391`), silently creating and caching a **new** `ConnectionPool` in `_connection_pools[self.alias]` (capturing whatever temporary settings are active during `close()`), even though line 395 ignores `self.pool` and calls `self.connection._pool.putconn(self.connection)` (verified locally).
     - If `OPTIONS["pool"]` is changed from `False` to `True` while a non-pooled connection is open, `_close()` takes the pooled branch and crashes with `AttributeError: 'NoneType' object has no attribute 'putconn'`.
     - If `OPTIONS["pool"]` is changed from `True` to `False` while a pooled connection is open, `_close()` takes the `else` branch and calls `self.connection.close()` instead of `putconn()`, closing the underlying socket without notifying the pool (`_nconns` is never decremented, permanently leaking a pool slot).
- **Impact:** Causes `ImproperlyConfigured` crashes during `close_pool()` / `ensure_timezone()` when no pool exists, `PoolClosed` / `KeyError` crashes under concurrent pool teardown/recreation, unintended pool instantiation during `close()`, and pool slot leaks or `AttributeError` when pool settings differ from how `self.connection` was opened.

### 5. `psycopg2` handling contradicts documentation and `close_if_health_check_failed()` triggers `self.pool` prematurely

- **Priority:** Medium
- **Location:** `django/db/backends/postgresql/base.py:203-224`, `django/db/backends/postgresql/base.py:290-292`, `django/db/backends/postgresql/base.py:501-505`, `docs/ref/databases.txt:270-271`, `tests/backends/postgresql/tests.py:348-354`
- **Evidence:**
  1. `docs/ref/databases.txt:270-271` documents: `"This option requires psycopg[pool] or psycopg-pool to be installed and is ignored with psycopg2."` (and `tests/backends/postgresql/tests.py:349` is named `test_connect_pool_setting_ignored_for_psycopg2`). However, `get_connection_params()` (`base.py:290-292`) raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")` rather than ignoring `"pool"` under `psycopg2`.
  2. Moreover, `close_if_health_check_failed()` (`base.py:501-505`) checks `if self.pool:` before checking `if self.connection is None:`. Both `BaseDatabaseWrapper._cursor()` (`django/db/backends/base/base.py:295-296`) and `set_autocommit()` (`base.py:472-473`) call `self.close_if_health_check_failed()` *before* `self.ensure_connection()` / `self.connect()` / `self.check_settings()` / `self.get_connection_params()`.
  3. Because `DatabaseWrapper.pool` (`base.py:217-222`) imports `psycopg_pool` *before* calling `self.get_connection_params()` (line 224) where `is_psycopg3` is checked, a `psycopg2` user with `OPTIONS["pool"] = True` who runs any normal query via `cursor()` or `set_autocommit()` (rather than calling `connect()` directly as in the test) fails with the misleading error `ImproperlyConfigured("Error loading psycopg_pool module.\nDid you install psycopg[pool]?")` instead of `"Database pooling requires psycopg >= 3"` (or ignoring the option as documented). (Verified locally.)
  4. For the same ordering reason, calling `cursor()` when `self.connection is None` and `self.in_atomic_block and self.closed_in_transaction` instantiates `self.pool` inside `close_if_health_check_failed()` before `ensure_connection()` raises `ProgrammingError`.
- **Impact:** Users on `psycopg2` who follow the documentation expecting `"pool"` to be ignored instead experience `ImproperlyConfigured` crashes, and on normal query execution (`cursor()` / ORM) receive the wrong diagnostic telling them to install `psycopg[pool]` rather than explaining that `psycopg >= 3` is required.

### 6. Checked-out pooled connection is permanently leaked if `get_new_connection()` raises after `self.pool.getconn()` (e.g., PostGIS adapter registration)

- **Priority:** Medium
- **Location:** `django/db/backends/postgresql/base.py:345-360`
- **Evidence:**
  1. In `BaseDatabaseWrapper.connect()` (`django/db/backends/base/base.py:256`), `self.connection = self.get_new_connection(conn_params)` does not assign `self.connection` until `get_new_connection()` returns.
  2. In `DatabaseWrapper.get_new_connection()` (`django/db/backends/postgresql/base.py:345-360`), once `connection = self.pool.getconn()` checks out a connection, there is no error handling to return it to the pool if subsequent code in `get_new_connection()` raises.
  3. In particular, the built-in PostGIS backend subclasses `DatabaseWrapper.get_new_connection()` (`django/contrib/gis/db/backends/postgis/base.py:125-129`), calling `connection = super().get_new_connection(conn_params)` and then running database queries via `self.register_geometry_adapters(connection)` (`TypeInfo.fetch(pg_connection, ...)`).
  4. If `register_geometry_adapters()` (or `connection.isolation_level = self.isolation_level` at line 352) raises a transient database/network error, `connection` is never returned via `putconn()`, and `self.connection` remains `None` so `close()` / `close_old_connections()` cannot return it. Because `psycopg_pool` does not reclaim garbage-collected connections that were never returned via `putconn()` (verified locally: `pool_available` drops to 0 and subsequent `getconn()` calls raise `PoolTimeout`), each failed checkout permanently consumes a pool slot.
- **Impact:** Transient database errors during `get_new_connection()` (most notably PostGIS adapter lookup queries) permanently leak pool slots until the pool is completely exhausted and all requests fail with `PoolTimeout`.

### 7. Empty dict `OPTIONS["pool"] = {}` silently disables connection pooling despite documentation

- **Priority:** Low
- **Location:** `django/db/backends/postgresql/base.py:204-206`, `django/db/backends/postgresql/base.py:290-292`, `django/db/backends/postgresql/features.py:97`, `docs/ref/databases.txt:255-258`
- **Evidence:**
  1. `docs/ref/databases.txt:255-258` documents that `"pool"` can be set `"to be a dict to be passed to ConnectionPool, or to True to use the ConnectionPool defaults"`.
  2. `DatabaseWrapper.pool` (`base.py:204-206`) uses a truthiness check: `if self.alias == NO_DB_ALIAS or not pool_options: return None`. The same truthiness check appears in `get_connection_params()` (`base.py:291`) and `DatabaseFeatures.django_test_skips` (`features.py:97`).
  3. Because `{}` is falsy in Python, configuring `OPTIONS = {"pool": {}}` (for example, dynamically constructing a pool options dict from optional environment variables that defaults to `{}`) causes `self.pool` to return `None` (verified locally), silently bypassing pooling with no warning or error.
- **Impact:** Users passing an empty dict `{}` expecting default `ConnectionPool` behavior as documented silently get no connection pooling at all.
