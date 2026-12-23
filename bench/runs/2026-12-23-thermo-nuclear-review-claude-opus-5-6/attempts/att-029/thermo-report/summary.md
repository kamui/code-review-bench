# Review of django/django#17914: connection pool support for PostgreSQL

Range reviewed: `bcccea3ef3..fad334e1a9`. There are six actionable findings: two high, two medium and two low.

No PostgreSQL server was available. The runtime evidence comes from the real `psycopg` 3.3.6 and `psycopg_pool` 3.3.3 talking to a small local fixture that speaks the PostgreSQL wire protocol and records the database name and backend PID of each connection. The autocommit finding was run on SQLite, against both `main` and the review head.

## Findings

### 1. [High] A stale pool can make the test runner use the real database instead of the test database

**Location:** `django/db/backends/postgresql/base.py` lines 202-246 (also 529-535), and `django/db/backends/postgresql/creation.py` lines 57-61 and 89-91.

Pools are cached in `_connection_pools` by alias only, and each pool freezes its connection kwargs, including `dbname`, when it is created. `BaseDatabaseCreation.create_test_db()` switches to the test database by calling `self.connection.close()` and then changing `settings_dict["NAME"]`. With pooling, `close()` only returns the connection to the pool. The PR adds `close_pool()` to `_clone_test_db()` and `_destroy_test_db()` but not to the creation path, so any pool that already exists for the alias keeps connecting to the original database. `get_new_connection()` ignores the freshly computed `conn_params` in that case.

Three triggers were reproduced through the real `create_test_db()` (with only `call_command` replaced by a probe). In each one `settings_dict["NAME"]` was `test_proddb` while `SELECT current_database()` returned `proddb`, both during `migrate` and afterwards. The same runs without a pool used `test_proddb`.

- A query ran before test setup, for example in `AppConfig.ready()` or at module import.
- `connection.pg_version` was read before test setup, which is what any `connection.features.is_postgresql_XX` check in a decorator does.
- The `postgres` maintenance database was not reachable. `_nodb_cursor()` then falls back to a wrapper built with `alias=self.alias` and the real database name. That wrapper creates and leaves behind the alias's pool, so a plain `manage.py test` is enough and no application code is involved.

The consequence is that `migrate` and the tests run against the configured, possibly production, database. `TransactionTestCase` teardown flushes tables, so this can destroy real data. `set_as_test_mirror()` and `setup_worker_connection()` change `NAME` in the same way and also leave an existing pool in place. The pool must be closed whenever `NAME` changes, and the `_nodb_cursor()` fallback must not register a pool under the real alias.

### 2. [High] `assume_role` combined with `pool` can never obtain a connection

**Location:** `django/db/backends/postgresql/base.py` lines 98-104 and 369-383.

`_configure_connection()` runs in a psycopg pool worker thread and calls `ensure_role(connection, self.ops, role_name)`. That calls `ops.compose_sql()`, which calls `mogrify(sql, params, self.connection)`, where `self.connection` is the Django `DatabaseWrapper` and not the raw connection being configured. In `psycopg_any.py`, `mogrify()` opens `connection.cursor()` on that wrapper. The wrapper has no connection yet, because its own thread is still waiting in `getconn()`, so the worker calls `connect()` and then `getconn()` on the same pool. It waits for a connection that only it can supply. This breaks the method's own comment that nothing may be accessed on `self` "aside from variables".

A stack dump of the worker showed this path: `_add_connection` → `_configure_connection` → `ensure_role` → `compose_sql` → `mogrify` → `cursor` → `ensure_connection` → `connect` → `get_new_connection` → `getconn` → `wait`. With `OPTIONS = {"assume_role": "app_owner", "pool": {...}}` the first query failed with `OperationalError: couldn't get a connection after 3.00 sec` (the timeout configured for the test), and `SET ROLE` was never sent. The same role without a pool worked, and so did the same pool without a role.

Any project that uses the documented `assume_role` option and turns on pooling loses all database access. Each request blocks for the pool timeout, 30 seconds by default, and then errors. The role statement needs to be composed against the raw connection passed to the configure callback. No test covers the two options together.

### 3. [Medium] With autocommit off, closing a connection inside `atomic()` now permanently breaks the wrapper on every backend

**Location:** `django/db/backends/base/base.py` lines 274-277.

The new guard raises `ProgrammingError` when `connection is None`, `in_atomic_block` and `closed_in_transaction` are all true. It assumes this means the code is still inside the atomic block, but that is not so when autocommit is disabled. In `Atomic.__exit__()`, the "Outermost block exit when autocommit was disabled" branch sets `connection.connection = None` and leaves both flags true, because it relies on the next `connect()` to reset them. The guard now runs before that `connect()`, so the flags are never cleared. `close()` cannot help, since it returns early when `closed_in_transaction` is set, and `close_old_connections()` skips a wrapper whose connection is `None`.

This was reproduced with a file-based SQLite database, `AUTOCOMMIT: False`, and `with transaction.atomic(): connection.close()`. After the block had exited, every query on the review head failed with `ProgrammingError: Cannot open a new connection in an atomic block.`, including after `connection.close()` and `close_old_connections()`. On `main` the same script reconnected and succeeded. With autocommit on, the review head also succeeded.

This is a regression in shared code and does not need pooling or PostgreSQL. A long-lived thread that hits it cannot use that database alias again unless something calls `connect()` explicitly. Either the exit branch must reset `in_atomic_block`, or the guard must distinguish an exited block from an active one.

### 4. [Medium] Closing connections before a fork no longer protects child processes, which then share one PostgreSQL socket

**Location:** `django/db/backends/postgresql/base.py` lines 200, 239-241 and 385-397.

Before this change, `connections.close_all()` closed the sockets, so a process could call it and then fork safely. With pooling, `_close()` calls `putconn()`, which keeps the socket open in the class-level `_connection_pools`. Forked children inherit that dictionary and its open sockets. The pool is not tied to a process ID, and nothing in the backend discards it after a fork. The pool's worker threads also do not survive the fork, so a child cannot grow the pool or replace a lost connection.

In the reproduction, a parent ran one query, called `connections.close_all()` and forked two children. With the pool, the parent and both children all reported backend PID 1001. Without the pool, each process got its own backend PID (1002, 1003 and 1004).

Processes that share a socket can interleave protocol messages, read each other's results and run statements inside each other's transactions. This affects preloading application servers, prefork task workers and management commands that use `multiprocessing` with fork, whenever the parent has touched the database first. The backend should drop inherited pools in the child without closing the parent's sessions, or at least provide and document a pool shutdown step to run before forking.

### 5. [Low] Subclass overrides of `ensure_role()` and `ensure_timezone()` are silently ignored, even without pooling

**Location:** `django/db/backends/postgresql/base.py` lines 362-383 and 401-408.

`init_connection_state()` used to call `self.ensure_timezone()` and `self.ensure_role()`, so a custom backend could override either one. The PR removes the `ensure_role()` method and calls module-level functions from `_configure_connection()` instead. `ensure_timezone()` still exists as a method, but connection setup no longer calls it.

A subclass overriding both methods, used without a pool, recorded calls to both on `main` and to neither on the review head. A custom backend that selects its role dynamically would therefore connect under the login role with no error, and code calling `connection.ensure_role()` now gets an `AttributeError`. These methods are undocumented, which is why this is low priority. Keeping them as methods that accept the raw connection would preserve the hooks and still work for the pool.

### 6. [Low] The documentation says `pool` is ignored with psycopg2, but it raises an error

**Location:** `docs/ref/databases.txt` lines 270-271.

The new text says the option "is ignored with ``psycopg2``". The code does the opposite: `get_connection_params()` raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")` at `django/db/backends/postgresql/base.py` lines 290-292, and the PR's own psycopg2 test asserts that error. The test is nevertheless named `test_connect_pool_setting_ignored_for_psycopg2`.

A user who relies on the documentation to share settings between psycopg2 and psycopg 3 environments will find that the psycopg2 environment cannot connect. The section also omits that `CONN_MAX_AGE` must be `0`, although any other value raises `ImproperlyConfigured`. This finding comes from reading the code, because psycopg2 is not installed in the review environment.

## Checked without a finding

- `ensure_timezone()` closing the pool: the only caller is the test-only `setting_changed` receiver. A connection still checked out from the old pool is closed when it is returned.
- PostGIS adapters are registered again on every checkout, so pooled connections opened before the extension was created still get them.
- `dbshell` reads named options only, so `pool` is not passed to `psql`.
- Concurrent first use of an alias is safe, because pools are created unopened and `setdefault()` picks one.

## Not tested

The live PostgreSQL tests, including the new pool tests, were not run because no server was available.
