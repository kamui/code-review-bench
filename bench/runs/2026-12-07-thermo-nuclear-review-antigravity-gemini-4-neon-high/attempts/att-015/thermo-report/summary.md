# Thermo Nuclear Review — `django/django#17914`

**Scope:** `bcccea3ef31c777b73cba41a6255cd866bf87237..fad334e1a9b54ea1acb8cce02a25934c5acfe99f` ("Refs #33497 -- Added connection pool support for PostgreSQL.")

---

### 1. `OPTIONS["assume_role"]` deadlocks and fails with `PoolTimeout` / `DatabaseError` when pooling is enabled

- **Priority:** High
- **Location:** `django/db/backends/postgresql/base.py` lines 98–104 (`ensure_role`), lines 228–234 (`DatabaseWrapper.pool`), and lines 369–383 (`DatabaseWrapper._configure_connection`)
- **Evidence:** `DatabaseWrapper.pool` registers the bound method `configure=self._configure_connection` on `psycopg_pool.ConnectionPool` (lines 228–234). `psycopg_pool` executes the `configure` callback inside its background worker threads (`psycopg_pool.ConnectionPool._connect`) whenever a physical connection is established. Inside `_configure_connection` (lines 380–381), `ensure_role(connection, self.ops, role_name)` is called, which invokes `ops.compose_sql("SET ROLE %s", [role_name])` (line 101). `DatabaseOperations.compose_sql` (`django/db/backends/postgresql/operations.py:192–193`) calls `mogrify(sql, params, self.connection)` (`django/db/backends/postgresql/psycopg_any.py:20–22`), where `self.connection` is the `DatabaseWrapper` instance created on the requesting thread. `mogrify()` opens `with connection.cursor() as cursor:` on that `DatabaseWrapper`:
  1. During initial pool opening, `self.connection` is `None` because the calling thread is still blocked inside `self.pool.getconn()`. The pool worker thread therefore runs `self.cursor()` -> `self.ensure_connection()` -> `self.connect()` -> `self.pool.getconn()`, recursively requesting a connection from the same pool it is trying to fill. All worker threads deadlock until `PoolTimeout` expires.
  2. Even if `self.connection` is already open on the owning thread when the pool later grows or replaces an expired connection, `self.cursor()` -> `self._prepare_cursor()` calls `self.validate_thread_sharing()` (`django/db/backends/base/base.py:287, 637–650`), raising `DatabaseError` because the pool worker thread ID does not match `self._thread_ident`.
  3. Additionally, binding `configure=self._configure_connection` to the class-level `_connection_pools` dict pins the creating thread's `DatabaseWrapper` instance (including its `queries_log` and helpers) in memory for the entire lifetime of the pool even after that thread exits.
  4. `tests/backends/postgresql/tests.py:395–408` (`test_connect_role`) did not catch this because it was switched to `no_pool_connection()`.
- **Failure / Impact:** Any PostgreSQL configuration combining `OPTIONS["pool"]` and `OPTIONS["assume_role"]` is completely unusable; every connection attempt hangs until `PoolTimeout` (default 30 seconds) and fails. Verified offline with a mock `ConnectionPool` `connection_class`, which reproduced the recursive `PoolTimeout` deadlock.

---

### 2. `_nodb_cursor()` fallback poisons the connection pool with the production database during `create_test_db()` (and DB name changes never close stale pools)

- **Priority:** High
- **Location:** `django/db/backends/postgresql/base.py` lines 524–541 (`DatabaseWrapper._nodb_cursor`) and lines 202–241 (`DatabaseWrapper.pool`); `django/db/backends/postgresql/creation.py` lines 57–91
- **Evidence:** `DatabaseWrapper.pool` (lines 204–208) caches pools globally in `_connection_pools[self.alias]` and only bypasses pooling when `self.alias == NO_DB_ALIAS`. While `BaseDatabaseWrapper._nodb_cursor()` (`django/db/backends/base/base.py:710`) creates its administrative connection with `alias=NO_DB_ALIAS`, the PostgreSQL fallback in `DatabaseWrapper._nodb_cursor()` (lines 529–535) constructs `conn = self.__class__({**self.settings_dict, "NAME": connection.settings_dict["NAME"]}, alias=self.alias)` using `self.alias` (e.g., `"default"`) rather than `NO_DB_ALIAS`. When `BaseDatabaseCreation.create_test_db()` (`django/db/backends/base/creation.py:62–66`) runs against a PostgreSQL server where the user cannot connect to the `'postgres'` database:
  1. `_create_test_db()` enters `_nodb_cursor()`, falls back to the first PostgreSQL database (`settings_dict["NAME"]`, i.e., the live/production database), and opens `conn.cursor()`.
  2. Because `conn.alias` is `"default"` (not `NO_DB_ALIAS`), `conn.pool` creates and opens `_connection_pools["default"]` with `kwargs["dbname"]` set to the production database name.
  3. `conn.close()` only returns the connection to `_connection_pools["default"]` via `putconn()`.
  4. `BaseDatabaseCreation.create_test_db()` then calls `self.connection.close()` (not `close_pool()`) and sets `settings_dict["NAME"] = test_database_name`.
  5. Subsequent `migrate` and test queries look up `_connection_pools["default"]` and receive connections to the **production database** instead of `test_database_name`.
  - Independently of the `_nodb_cursor()` fallback, `DatabaseCreation` only calls `close_pool()` in `_clone_test_db()` and `_destroy_test_db()`. It does not close any existing pool when `settings_dict["NAME"]` changes in `create_test_db()`, `set_as_test_mirror()`, `setup_worker_connection()`, or `destroy_test_db(keepdb=True)` (which skips `_destroy_test_db()` before restoring `old_database_name`).
- **Failure / Impact:** Running `manage.py test` with `OPTIONS["pool"]` enabled on environments without access to the `'postgres'` database silently runs migrations and destructive test operations (`FLUSH`/`TRUNCATE`/`DELETE`) against the non-test/production database instead of the test database. Verified offline: after simulating `_nodb_cursor()` fallback and updating `settings_dict["NAME"] = "test_prod_db"`, `connection.connect()` returned a connection to `"prod_db"`.

---

### 3. `BaseDatabaseWrapper.ensure_connection()` permanently bricks connections across all backends after closing a connection inside `atomic()` when `autocommit=False`

- **Priority:** High
- **Location:** `django/db/backends/base/base.py` lines 271–279 (`BaseDatabaseWrapper.ensure_connection`)
- **Evidence:** The PR adds a check in `BaseDatabaseWrapper.ensure_connection()` (lines 274–277):
  ```python
  if self.in_atomic_block and self.closed_in_transaction:
      raise ProgrammingError(
          "Cannot open a new connection in an atomic block."
      )
  ```
  Trace what happens on any database backend (SQLite file DB, PostgreSQL with or without pooling, MySQL, Oracle) when autocommit is disabled (`AUTOCOMMIT=False` or `connection.set_autocommit(False)`):
  1. Entering `with transaction.atomic():` sees `not connection.get_autocommit()`, sets `connection.in_atomic_block = True` and `connection.commit_on_exit = False`, and appends a savepoint ID to `connection.savepoint_ids` (`django/db/transaction.py:198–214`).
  2. Calling `connection.close()` inside the `atomic()` block sets `connection.closed_in_transaction = True` and `connection.needs_rollback = True` (`django/db/backends/base/base.py:357–359`).
  3. Exiting the outermost `atomic()` block (`django/db/transaction.py:230–234, 309–313`) pops `savepoint_ids` (so line 234 `connection.in_atomic_block = False` does not execute), and in the `finally` block enters `elif not connection.savepoint_ids and not connection.commit_on_exit: if connection.closed_in_transaction: connection.connection = None`, skipping `else: connection.in_atomic_block = False`.
  4. Previously, the next query outside the `atomic()` block called `ensure_connection()` -> `connect()`, which reset `self.in_atomic_block = False` and `self.closed_in_transaction = False` (`django/db/backends/base/base.py:241–250`), cleanly recovering the connection.
  5. With the new check in `ensure_connection()`, `self.connection` is `None`, `self.in_atomic_block` is still `True`, and `self.closed_in_transaction` is still `True`, so `ensure_connection()` raises `ProgrammingError("Cannot open a new connection in an atomic block.")` even after all `atomic()` blocks have exited. Calling `close()` returns immediately (`closed_in_transaction` is True / `connection is None`), `close_if_unusable_or_obsolete()` returns immediately (`connection is None`), and `commit()`/`rollback()`/`set_autocommit()` raise `TransactionManagementError` (`in_atomic_block` is True).
- **Failure / Impact:** Breaks existing connection recovery on all Django database backends whenever a connection is closed inside an `atomic()` block under `autocommit=False`, permanently bricking that thread's `DatabaseWrapper` for the remainder of the thread's lifetime. Verified live offline against SQLite (`file` DB): after exiting the `atomic()` block, subsequent queries permanently failed with `ProgrammingError: Cannot open a new connection in an atomic block.`.

---

### 4. Test database teardown fails with `ObjectInUse` when a mirror alias uses connection pooling

- **Priority:** Medium
- **Location:** `django/db/backends/postgresql/creation.py` lines 89–91 (`DatabaseCreation._destroy_test_db`)
- **Evidence:** When a project defines a test mirror (`TEST: {"MIRROR": "default"}`) or multiple aliases sharing the same `test_db_signature()`, `setup_databases()` configures the mirror alias to point to the primary's test database (`django/test/utils.py:220–230`). During tests, each alias opens its own `ConnectionPool` in `DatabaseWrapper._connection_pools[alias]`. At test teardown, `TestCase.tearDownClass()` (`django/test/testcases.py:1415–1416`) and `TransactionTestCase._post_teardown()` (`django/test/testcases.py:1211–1212`) only call `conn.close()`, which returns connections to each alias's pool via `putconn()` while keeping `min_size` (default 4) physical PostgreSQL connections open. `teardown_databases()` (`django/test/utils.py:358–370`) only calls `destroy_test_db()` on the primary alias (`destroy=True`), so `_destroy_test_db()` only calls `self.connection.close_pool()` for the primary alias and leaves every mirror alias's pool open against the test database.
- **Failure / Impact:** `DROP DATABASE` in `BaseDatabaseCreation._destroy_test_db()` fails with PostgreSQL `ObjectInUse` (`OperationalError: database "..." is being accessed by other users`) whenever any mirror alias has opened a pooled connection during the test run.

---

### 5. `close_pool()` and `get_new_connection()` spuriously instantiate pools and race under concurrency (`KeyError`, `PoolClosed`, unexpected `ImproperlyConfigured`)

- **Priority:** Medium
- **Location:** `django/db/backends/postgresql/base.py` lines 239–246 (`DatabaseWrapper.pool`, `DatabaseWrapper.close_pool`) and lines 345–349 (`DatabaseWrapper.get_new_connection`)
- **Evidence:**
  1. `close_pool()` (lines 243–246) checks `if self.pool:` before calling `self.pool.close()` and `del self._connection_pools[self.alias]`. When `self.alias` is not in `_connection_pools`, evaluating `self.pool` instantiates a brand-new `ConnectionPool` (checking `CONN_MAX_AGE`, importing `psycopg_pool`, and calling `get_connection_params()`) only to immediately close and delete it. Consequently, calling `close_pool()` (directly, via `_destroy_test_db()` for multiple parallel clones, or via `ensure_timezone()` on `TIME_ZONE`/`USE_TZ` `setting_changed` signals) raises `ImproperlyConfigured` if `CONN_MAX_AGE != 0` or `psycopg_pool` is not installed, even when no pool was ever created (verified offline).
  2. `close_pool()` calls `self.pool.close()`—which blocks up to 5 seconds joining worker threads—*before* removing `self.alias` from `self._connection_pools`. During that window, concurrent threads calling `get_new_connection()` fetch the closing/closed pool and fail on `self.pool.open()` with `PoolClosed` (`OperationalError`), and concurrent `close_pool()` calls raise `KeyError` on `del self._connection_pools[self.alias]`.
  3. `get_new_connection()` (lines 345–348) evaluates the `self.pool` property three separate times (`if self.pool:`, `self.pool.open()`, `self.pool.getconn()`). If `close_pool()` deletes the entry between `self.pool.open()` and `self.pool.getconn()`, the third lookup creates a new *unopened* `ConnectionPool(open=False)` and immediately calls `getconn()`, raising `PoolClosed("the pool '...' is not open yet")`. Likewise, line 241 (`return self._connection_pools[self.alias]` after `setdefault`) can raise `KeyError` if `close_pool()` deletes the key concurrently.
- **Failure / Impact:** Spurious `ConnectionPool` creation and unexpected `ImproperlyConfigured` errors when closing non-existent pools or changing timezone settings, plus `PoolClosed` and `KeyError` crashes under concurrent pool teardown/recreation.

---

### 6. `_close()` checks `if self.pool:` instead of the connection's own pool, recreating closed pools, crashing with `AttributeError`, or leaking pool slots

- **Priority:** Medium
- **Location:** `django/db/backends/postgresql/base.py` lines 385–399 (`DatabaseWrapper._close`)
- **Evidence:** `_close()` checks `if self.pool:` (line 391) and then executes `self.connection._pool.putconn(self.connection)` (line 395), rather than checking whether `self.connection` itself came from a pool (e.g., `getattr(self.connection, "_pool", None)`):
  1. When `close_pool()` is called while `self.connection` is checked out (e.g., `ensure_timezone()` during `override_settings(TIME_ZONE=...)`, or another thread calling `close_pool()`) and `self.close()` runs afterward, evaluating `if self.pool:` sees `self.alias` missing from `_connection_pools` and **creates and stores a brand-new `ConnectionPool`** in `_connection_pools[self.alias]` during a close operation (verified offline).
  2. If `OPTIONS["pool"]` is enabled while a non-pooled `psycopg.Connection` is open, `self.connection` has no `_pool` attribute (`hasattr(psycopg.Connection, "_pool")` is `False`), so `_close()` raises `AttributeError: 'Connection' object has no attribute '_pool'`.
  3. Conversely, if `OPTIONS["pool"]` is disabled while a pooled connection is open, `if self.pool:` is `False`, so `_close()` calls `self.connection.close()` instead of `putconn()`. Because `psycopg.Connection.__del__` does not notify the pool and `putconn()` is never called, that connection slot is permanently leaked from `pool._nconns`.
- **Failure / Impact:** Unexpectedly recreates pools immediately after `close_pool()` (e.g., on timezone setting changes), crashes with `AttributeError` when closing a non-pooled connection after enabling pooling, or permanently depletes pool capacity if pooling is toggled off while a connection is open.

---

### 7. `psycopg2` handling contradicts the documentation and raises a misleading `psycopg_pool` import error on `cursor()` / `ensure_timezone()`

- **Priority:** Medium
- **Location:** `django/db/backends/postgresql/base.py` lines 203–224 (`DatabaseWrapper.pool`), lines 290–292 (`get_connection_params`), and lines 501–505 (`close_if_health_check_failed`); `docs/ref/databases.txt` lines 270–271; `tests/backends/postgresql/tests.py` lines 348–354
- **Evidence:** `docs/ref/databases.txt` lines 270–271 state: *"This option requires `psycopg[pool]` or `psycopg-pool` to be installed and is ignored with `psycopg2`."* (matching the test name `test_connect_pool_setting_ignored_for_psycopg2`). However, `get_connection_params()` (lines 290–292) raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")` instead of ignoring the option. Furthermore, normal Django ORM execution (`connection.cursor()` / `connection.set_autocommit()`) invokes `close_if_health_check_failed()` (lines 501–505) *before* `ensure_connection()`/`get_connection_params()`, and `ensure_timezone()` invokes `close_pool()`. Both evaluate `self.pool`, which tries `from psycopg_pool import ConnectionPool` at line 218 *before* checking `is_psycopg3` or calling `get_connection_params()` at line 224. Verified offline with `is_psycopg3 = False` and `psycopg_pool` absent: `connection.connect()` raised `ImproperlyConfigured("Database pooling requires psycopg >= 3")`, while `connection.cursor()` and `connection.ensure_timezone()` raised `ImproperlyConfigured("Error loading psycopg_pool module.\nDid you install psycopg[pool]?")`.
- **Failure / Impact:** Users on `psycopg2` relying on the documented behavior (`"ignored with psycopg2"`) crash with `ImproperlyConfigured`, and standard ORM calls (`cursor()`) mislead them into installing `psycopg[pool]` instead of reporting that pooling requires `psycopg >= 3` (or ignoring the option).

---

### 8. `OPTIONS["pool"]` treats an empty dict `{}` as disabled and raises `TypeError` for Django-managed `ConnectionPool` kwargs

- **Priority:** Low
- **Location:** `django/db/backends/postgresql/base.py` lines 204–206 and 228–234; `django/db/backends/postgresql/features.py` line 97; `docs/ref/databases.txt` lines 255–258
- **Evidence:** `docs/ref/databases.txt` lines 255–258 specify that `"pool"` can be *"a dict to be passed to `psycopg_pool.ConnectionPool`, or to `True` to use the `ConnectionPool` defaults"*.
  1. `DatabaseWrapper.pool` (line 205) checks `if self.alias == NO_DB_ALIAS or not pool_options: return None` (and `features.py:97` checks `if self.connection.settings_dict["OPTIONS"].get("pool"):`). Because `{}` is falsy in Python, setting `"pool": {}` (e.g., an options dict built dynamically from optional environment variables) silently disables connection pooling instead of using `ConnectionPool` defaults (verified offline: `connection.pool` returned `None`).
  2. Lines 228–234 invoke `ConnectionPool(kwargs=connect_kwargs, open=False, configure=self._configure_connection, check=..., **pool_options)`. Passing any of `kwargs`, `open`, `configure`, or `check` inside `OPTIONS["pool"]` (such as `open=False` from `psycopg_pool`'s own examples, or a custom `check`/`configure` hook) raises `TypeError: ConnectionPool.__init__() got multiple values for keyword argument '...'`, without validation or documentation of reserved keys.
- **Failure / Impact:** `"pool": {}` silently runs without a connection pool, and documented `ConnectionPool` parameters that collide with Django's internal arguments crash with an unhandled `TypeError`.
