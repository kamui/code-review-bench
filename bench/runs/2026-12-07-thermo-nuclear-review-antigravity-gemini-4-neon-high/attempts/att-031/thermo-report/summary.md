# Security and Correctness Review — `django/django#17914`

Audit of commit `fad334e1a9b54ea1acb8cce02a25934c5acfe99f` (`main...review-head`, base `bcccea3ef31c777b73cba41a6255cd866bf87237`) adding PostgreSQL connection pool support via `psycopg_pool.ConnectionPool`.

---

## Findings

### 1. [High] `OPTIONS["assume_role"]` combined with `OPTIONS["pool"]` deadlocks and fails thread-sharing validation in pool worker threads

- **Priority:** High
- **Location:** `django/db/backends/postgresql/base.py` lines 98–104 (also lines 228–234, 369–383)
- **Evidence:**
  `DatabaseWrapper.pool` (`django/db/backends/postgresql/base.py:228-234`) configures the shared `ConnectionPool` with `configure=self._configure_connection`, binding the `DatabaseWrapper` instance of whichever thread first accesses `.pool`. When `psycopg_pool` creates a connection inside one of its background worker threads (`pool-N-worker-*`), `ConnectionPool._connect()` invokes `self._configure_connection(conn)` (`django/db/backends/postgresql/base.py:369-383`), which calls `ensure_role(connection, self.ops, role_name)` (`django/db/backends/postgresql/base.py:98-104`). Despite the comment in `_configure_connection` warning not to access anything on `self` aside from variables, `ensure_role()` executes:
  ```python
  sql = ops.compose_sql("SET ROLE %s", [role_name])
  ```
  `DatabaseOperations.compose_sql()` (`django/db/backends/postgresql/operations.py:192-193`) calls `mogrify(sql, params, self.connection)`, where `self.connection` is the `DatabaseWrapper` (`self`). In `django/db/backends/postgresql/psycopg_any.py:20-22`, `mogrify()` calls `with connection.cursor() as cursor:` on that `DatabaseWrapper`.
- **Failure / Impact:**
  1. During pool startup, `self.connection` on the initiating thread's `DatabaseWrapper` is still `None` (the initiating thread is blocked inside `self.pool.getconn()` waiting for the worker to finish `_configure`). The worker thread enters `self.cursor()` -> `self.ensure_connection()` -> `self.connect()` -> `self.pool.getconn()`, deadlocking against the very pool it is populating (and concurrently mutating the initiating thread's `DatabaseWrapper` state) until `PoolTimeout` is raised (wrapped as `OperationalError`).
  2. If `self.connection` on the initiating `DatabaseWrapper` is already non-`None`, `self._prepare_cursor()` calls `self.validate_thread_sharing()`, which immediately raises `DatabaseError` because the pool worker thread's `_thread.get_ident()` does not match `self._thread_ident`.
  3. Because `ConnectionPool._add_connection()` catches exceptions from `_connect()` and retries with backoff, no pooled connection can ever become ready when both `OPTIONS["pool"]` and `OPTIONS["assume_role"]` are configured, completely breaking `assume_role` under pooling. Additionally, binding `self._configure_connection` in the process-wide `_connection_pools` dict retains the first thread's `DatabaseWrapper` instance (including `queries_log`, `ops`, etc.) in memory for the lifetime of the pool even after that thread exits.

---

### 2. [High] `BaseDatabaseWrapper.ensure_connection()` permanently bricks connections after `close()` inside `transaction.atomic()` when autocommit is disabled

- **Priority:** High
- **Location:** `django/db/backends/base/base.py` lines 271–279
- **Evidence:**
  The PR adds the following guard to `BaseDatabaseWrapper.ensure_connection()`:
  ```python
  if self.connection is None:
      if self.in_atomic_block and self.closed_in_transaction:
          raise ProgrammingError(
              "Cannot open a new connection in an atomic block."
          )
      with self.wrap_database_errors:
          self.connect()
  ```
  When autocommit is disabled (`DATABASES[...]["AUTOCOMMIT"] = False` or after calling `transaction.set_autocommit(False)`), `Atomic.__enter__` (`django/db/transaction.py:198-203`) sets `connection.in_atomic_block = True` and `connection.commit_on_exit = False`. If `connection.close()` is called inside the `atomic()` block, `BaseDatabaseWrapper.close()` sets `self.closed_in_transaction = True` and `self.needs_rollback = True`. When exiting the outermost `atomic()` block, `Atomic.__exit__` (`django/db/transaction.py:309-313`) runs:
  ```python
  elif not connection.savepoint_ids and not connection.commit_on_exit:
      if connection.closed_in_transaction:
          connection.connection = None
      else:
          connection.in_atomic_block = False
  ```
  Notice that `connection.in_atomic_block` is never reset to `False` when `connection.closed_in_transaction` is `True`.
- **Failure / Impact:**
  Before this PR, the next database operation after exiting the `atomic()` block saw `self.connection is None` in `ensure_connection()` and called `self.connect()`, which explicitly reset `self.in_atomic_block = False` and `self.closed_in_transaction = False` (`django/db/backends/base/base.py:241-250`) and recovered cleanly. With this PR, exiting the `atomic()` block leaves `connection.connection is None`, `connection.in_atomic_block is True`, and `connection.closed_in_transaction is True`. Every subsequent query, cursor creation, or new `atomic()` block on that thread—across **all** Django database backends (SQLite, PostgreSQL, MySQL, Oracle), with or without pooling—permanently fails with `ProgrammingError("Cannot open a new connection in an atomic block.")` even though no atomic block is active. Neither `connection.close()` nor `close_old_connections()` (`close_if_unusable_or_obsolete()`) can recover the connection because both return early when `self.connection is None`.

---

### 3. [High] Missing pool invalidation/teardown in test database lifecycle can run migrations and tests against the non-test (production) database or break `DROP DATABASE`

- **Priority:** High
- **Location:** `django/db/backends/postgresql/creation.py` lines 57–91 (interacting with `django/db/backends/postgresql/base.py` lines 200–246, 507–544)
- **Evidence:**
  `DatabaseWrapper._connection_pools` caches `ConnectionPool` instances keyed solely by `self.alias`, capturing `connect_kwargs` (including `"dbname": settings_dict["NAME"]`) once at pool creation time. `django/db/backends/postgresql/creation.py` only calls `self.connection.close_pool()` inside `_clone_test_db()` (line 61) and `_destroy_test_db()` (line 90), leaving multiple test database transitions unhandled:
  1. **`create_test_db()` and `_nodb_cursor()` fallback:** `BaseDatabaseCreation.create_test_db()` (`django/db/backends/base/creation.py:62-67`) calls `self._create_test_db()`, then `self.connection.close()` (which only returns the connection to the pool via `putconn()` and does *not* close the pool), then mutates `settings_dict["NAME"] = test_database_name` before running `migrate` and the test suite. In `django/db/backends/postgresql/base.py:524-541`, if connecting to the `'postgres'` database fails during `_nodb_cursor()`, the fallback constructs a temporary `DatabaseWrapper` with `NAME` set to the non-test database and **`alias=self.alias`** (instead of `NO_DB_ALIAS`). Because `self.alias != NO_DB_ALIAS`, this populates and opens `_connection_pools[self.alias]` pointing at the original/non-test database and leaves it open after `conn.close()`. The exact same stale-pool condition also occurs if any query opened a pooled connection for `self.alias` prior to `create_test_db()`.
  2. **Mirrored and deduplicated aliases during `teardown_databases()`:** `teardown_databases()` (`django/test/utils.py:358-370`) only calls `destroy_test_db()` on primary non-mirror aliases (`destroy=True`). Any alias configured with `TEST: {"MIRROR": "default"}` (or sharing the same test DB signature) maintains its own `_connection_pools[alias]` entry with open idle connections (`min_size=4` by default) to the test database, which is never closed before `_destroy_test_db()` executes `DROP DATABASE`.
  3. **`destroy_test_db(keepdb=True)`, `setup_worker_connection()`, and `set_as_test_mirror()`:** When `keepdb=True`, `destroy_test_db()` (`django/db/backends/base/creation.py:310-316`) skips `_destroy_test_db()` (so `close_pool()` is never called) while restoring `settings_dict["NAME"] = old_database_name`, leaving `_connection_pools[alias]` pointed at `test_<name>`. Likewise, `setup_worker_connection()` (`base/creation.py:377-384`) and `set_as_test_mirror()` (`base/creation.py:106-111`) update `settings_dict["NAME"]` without closing any existing pool for that alias.
- **Failure / Impact:**
  When the `_nodb_cursor()` fallback triggers (e.g., restricted PostgreSQL accounts without access to the `postgres` database) or a connection was opened before `create_test_db()`, `migrate` and the entire test suite execute against the **non-test / production database** instead of `test_<name>`, risking destructive schema changes and data loss. In multi-database configurations with test mirrors, `DROP DATABASE` fails at teardown with `OperationalError: database "test_..." is being accessed by other users`. With `keepdb=True` or worker/mirror rebinding, subsequent connections continue targeting the wrong database name.

---

### 4. [Medium] `close_pool()` and `get_new_connection()` suffer from eager pool instantiation and concurrency races

- **Priority:** Medium
- **Location:** `django/db/backends/postgresql/base.py` lines 243–246 and 345–348
- **Evidence:**
  `close_pool()` (`django/db/backends/postgresql/base.py:243-246`) is implemented as:
  ```python
  def close_pool(self):
      if self.pool:
          self.pool.close()
          del self._connection_pools[self.alias]
  ```
  And `get_new_connection()` (`django/db/backends/postgresql/base.py:345-348`) is implemented as:
  ```python
  if self.pool:
      # If nothing else has opened the pool, open it now.
      self.pool.open()
      connection = self.pool.getconn()
  ```
- **Failure / Impact:**
  1. **Unintended pool creation / crashes in `close_pool()`:** Because `self.pool` lazily constructs a `ConnectionPool` whenever `self.alias not in self._connection_pools`, calling `close_pool()` when no pool exists (for example, via `ensure_timezone()` on `@override_settings(TIME_ZONE=...)` or `@override_settings(USE_TZ=...)`, or on subsequent iterations of parallel `_clone_test_db()`) instantiates a brand-new `ConnectionPool` only to immediately close and delete it. If `CONN_MAX_AGE != 0`, `NAME == ""`, or `psycopg_pool` is absent, `close_pool()` / `ensure_timezone()` crashes with `ImproperlyConfigured` even though no pool was ever created.
  2. **Race window in `close_pool()`:** `self.pool.close()` marks the pool closed and blocks up to 5 seconds joining worker threads *before* `del self._connection_pools[self.alias]` runs. Any concurrent thread calling `self.pool` during this window receives the closing/closed pool and fails with `PoolClosed` (`OperationalError`). Concurrent calls to `close_pool()` also race on `del self._connection_pools[self.alias]` and raise `KeyError`.
  3. **TOCTOU race in `get_new_connection()`:** `self.pool` is evaluated three separate times instead of once into a local variable. If `close_pool()` removes `self.alias` from `_connection_pools` between `self.pool.open()` and `self.pool.getconn()`, the third `self.pool` lookup creates a fresh unopened pool (`open=False`) and calls `.getconn()` on it without calling `.open()`, raising `PoolClosed("the pool ... is not open yet")`.

---

### 5. [Medium] `_close()` and `close_if_health_check_failed()` misuse `if self.pool:`, recreating closed pools, crashing or leaking pool slots, and bypassing `check_settings()`

- **Priority:** Medium
- **Location:** `django/db/backends/postgresql/base.py` lines 385–399 and 501–505
- **Evidence:**
  In `_close()` (`django/db/backends/postgresql/base.py:391-399`):
  ```python
  if self.pool:
      self.connection._pool.putconn(self.connection)
      self.connection = None
  else:
      return self.connection.close()
  ```
  And in `close_if_health_check_failed()` (`django/db/backends/postgresql/base.py:501-505`):
  ```python
  def close_if_health_check_failed(self):
      if self.pool:
          # The pool only returns healthy connections.
          return
      return super().close_if_health_check_failed()
  ```
- **Failure / Impact:**
  1. **Re-creating a pool during `_close()`:** If `close_pool()` was called while `self.connection` was still checked out (for example, `ensure_timezone()` called during a `TestCase` transaction when `TIME_ZONE`/`USE_TZ` changes), later calling `self.close()` evaluates `if self.pool:` and instantiates a brand-new `ConnectionPool` in `_connection_pools[self.alias]` as a side effect of closing the old connection.
  2. **Crash or permanent pool-slot leak on mismatched connection origin:** `_close()` checks the current `self.pool` setting rather than whether `self.connection` actually originated from a pool (`getattr(self.connection, "_pool", None)`). If `self.connection` was opened non-pooled and `OPTIONS["pool"]` is later enabled, `self.connection._pool` is `None`, crashing `_close()` with `AttributeError: 'NoneType' object has no attribute 'putconn'`. Conversely, if `self.connection` was checked out from a pool and `OPTIONS["pool"]` is later set to `False`, `_close()` calls `self.connection.close()` instead of `putconn()`; because `close_returns=False` (default), `psycopg.Connection.close()` finishes the socket without returning the connection to the pool, permanently leaking that slot in `pool._nconns`.
  3. **Eager pool creation before `check_settings()` and `ensure_connection()`:** `BaseDatabaseWrapper._cursor()` (`base/base.py:295`) and `set_autocommit()` (`base/base.py:472`) call `self.close_if_health_check_failed()` *before* `self.ensure_connection()` (even when `self.connection is None`). Evaluating `if self.pool:` unconditionally in `close_if_health_check_failed()` constructs and caches a `ConnectionPool` outside `wrap_database_errors` before `BaseDatabaseWrapper.connect()` runs `self.check_settings()` (e.g., rejecting `TIME_ZONE` when `USE_TZ=False`) or before `ensure_connection()` rejects opening a connection inside a closed atomic block.

---

### 6. [Medium] `psycopg2` pooling behavior contradicts documentation and raises the wrong `ImproperlyConfigured` error on query execution

- **Priority:** Medium
- **Location:** `docs/ref/databases.txt` lines 270–271 (also `django/db/backends/postgresql/base.py` lines 203–224, 290–292, 501–505; `tests/backends/postgresql/tests.py` lines 348–354)
- **Evidence:**
  `docs/ref/databases.txt:270-271` explicitly documents:
  ```rst
  This option requires ``psycopg[pool]`` or :pypi:`psycopg-pool` to be installed
  and is ignored with ``psycopg2``.
  ```
  However, `get_connection_params()` (`django/db/backends/postgresql/base.py:290-292`) does not ignore the option—it raises:
  ```python
  if pool_options and not is_psycopg3:
      raise ImproperlyConfigured("Database pooling requires psycopg >= 3")
  ```
  Furthermore, during normal query execution (`connection.cursor()` or `set_autocommit()`) or `ensure_timezone()` / `close_pool()`, `self.pool` is evaluated *before* `get_connection_params()` is ever called. Inside `DatabaseWrapper.pool` (`lines 217-224`), `from psycopg_pool import ConnectionPool` executes *before* `self.get_connection_params()`.
- **Failure / Impact:**
  1. Users relying on the documentation ("is ignored with `psycopg2`")—for example, in mixed `psycopg2`/`psycopg` deployments—will suffer startup/query crashes with `ImproperlyConfigured` instead of the option being ignored.
  2. When running with `psycopg2` and without `psycopg_pool` installed (the typical `psycopg2` environment), calling `connection.cursor()` (or any ORM query) raises the misleading `ImproperlyConfigured("Error loading psycopg_pool module.\nDid you install psycopg[pool]?")` instead of `"Database pooling requires psycopg >= 3"`. The new test `test_connect_pool_setting_ignored_for_psycopg2` (`tests/backends/postgresql/tests.py:349-354`) both contradicts its own name and calls `new_connection.connect()` directly, bypassing `close_if_health_check_failed()` and masking this bug.

---

### 7. [Low] `OPTIONS["pool"] = {}` (empty dict) silently disables connection pooling

- **Priority:** Low
- **Location:** `django/db/backends/postgresql/base.py` lines 204–206 (also `django/db/backends/postgresql/base.py:290-291`, `django/db/backends/postgresql/features.py:97`, `docs/ref/databases.txt:255-258`)
- **Evidence:**
  `docs/ref/databases.txt:255-258` states that `"pool"` can be set `"to be a dict to be passed to ConnectionPool, or to True to use the ConnectionPool defaults"`. However, `DatabaseWrapper.pool` (`django/db/backends/postgresql/base.py:204-206`) checks:
  ```python
  pool_options = self.settings_dict["OPTIONS"].get("pool")
  if self.alias == NO_DB_ALIAS or not pool_options:
      return None
  ```
  The same truthiness check is used in `get_connection_params()` (`line 291`) and `DatabaseFeatures.django_test_skips` (`django/db/backends/postgresql/features.py:97`).
- **Failure / Impact:**
  Because an empty dict `{}` is falsy in Python, configuring `"pool": {}` (for example, when dynamically building pool kwargs with defaults) silently disables connection pooling instead of creating a `ConnectionPool` with default parameters.
