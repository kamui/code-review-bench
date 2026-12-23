# Thermo-nuclear review: django/django#17914

**Range:** `bcccea3ef3..fad334e1a9` (connection pool support for PostgreSQL)

**Verdict:** this should not merge as it stands. Running the test suite with pooling enabled can write to and truncate the real database, `assume_role` does not work with the pool at all, and the new guard in the shared base wrapper breaks a recovery path on every backend, with or without pooling.

## 1. Critical: the pool ignores database name changes, so `manage.py test` can migrate and truncate the production database

**Priority:** Critical
**Location:** `django/db/backends/postgresql/base.py:200-241` (`_connection_pools`, `pool`) and `get_new_connection()` at `:345-348`. The missing `close_pool()` calls belong in `django/db/backends/postgresql/creation.py:56-91`.

Pools are cached in a class-level dict keyed only by alias, and the connection kwargs, including `dbname`, are frozen when the pool is first built. `get_new_connection()` ignores the freshly computed `conn_params` whenever a pool exists. `BaseDatabaseCreation.create_test_db()` calls `connection.close()`, changes `settings_dict["NAME"]` to the test database, then runs `migrate`. The patch closes the pool when cloning and destroying test databases, but not at this switch. A pool that already exists for the alias therefore keeps handing out connections to the original database.

Two ordinary routes create that pool too early:

1. The role cannot connect to the `postgres` maintenance database. `_nodb_cursor()` (`base.py:524-541`) then falls back to a wrapper with `alias=self.alias` and the real database's `NAME`. The `NO_DB_ALIAS` exemption in `pool` does not apply, so the fallback itself registers a pool for `default` that points at production. This happens on every run in such an environment.
2. Anything touches the database before test setup, for example a module-level check of `connection.features.is_postgresql_15` (which reads `pg_version`) or a query in `AppConfig.ready()`.

I reproduced both with the real psycopg and psycopg_pool against a local wire-protocol fixture. With `"pool": True`, `CREATE DATABASE "test_prod"` was issued, but the statements standing in for `migrate`, `createcachetable` and the `TransactionTestCase` flush (`TRUNCATE`) all arrived on `prod`, while `settings_dict["NAME"]` said `test_prod`. Without the pool, the same scripts sent them all to `test_prod`.

**Impact:** irreversible data loss in the configured, non-test database from running the test suite. The pool needs to be closed when the test database name is swapped in, and the `_nodb_cursor()` fallback must not use or register the alias's pool.

## 2. High: `assume_role` combined with `pool` deadlocks, so no connection can ever be obtained

**Priority:** High
**Location:** `django/db/backends/postgresql/base.py:98-104` (`ensure_role`), called from `_configure_connection()` at `:369-383`, which is registered as the pool's `configure` callback at `:231`.

`ensure_role()` receives the raw psycopg connection but builds its SQL with `ops.compose_sql()`. That calls `mogrify(sql, params, self.connection)` (`operations.py:192-193`), and `mogrify()` opens `connection.cursor()` on the Django wrapper (`psycopg_any.py`), not on the raw connection. The callback runs in a pool worker thread while the requesting thread is blocked in `getconn()`, so the wrapper's `connection` is still `None`. The worker re-enters `ensure_connection()`, `connect()` and `pool.getconn()`, and waits for a connection that only the workers can supply. All three default workers block this way. If the wrapper already had a connection, the worker would instead fail `validate_thread_sharing()`. This contradicts the comment in `_configure_connection()` that nothing there touches `self` beyond variables.

I reproduced it with `OPTIONS={"assume_role": "app_role", "pool": {"timeout": 6, "max_size": 4}}`. Three connections opened and ran the time zone statement, `SET ROLE` was never sent, and the first query failed with `OperationalError: couldn't get a connection after 6.00 sec`. The same configuration without `pool` sent `SET ROLE 'app_role'` and succeeded.

**Impact:** two documented options cannot be used together. Every query hangs for the pool timeout (30 seconds by default) and then fails with an error that does not mention the role. No added test covers the combination.

## 3. High: the new `ensure_connection()` guard permanently breaks a connection closed inside `atomic()` when autocommit is off, on every backend

**Priority:** High
**Location:** `django/db/backends/base/base.py:274-277`

The guard raises `ProgrammingError` whenever `connection is None`, `in_atomic_block` and `closed_in_transaction` all hold. That state is not limited to being inside an atomic block. When autocommit was already off on entry, `Atomic.__exit__()` (the final `elif not connection.savepoint_ids and not connection.commit_on_exit` branch in `django/db/transaction.py`) handles a closed connection by setting `connection.connection = None` and leaves both flags set. It relied on the next `connect()` to reset them, and `connect()` still has the comment "In case the previous connection was closed while in an atomic block". The guard now raises before `connect()` can run. `close()` cannot help, because it returns early when `closed_in_transaction` is set.

I reproduced it on file-based SQLite with no pool: `set_autocommit(False)`, then `with atomic(): connection.close()`, then a query after the block. On the base revision the query reconnects and returns `(1,)`. On the review head every query raises `ProgrammingError: Cannot open a new connection in an atomic block.`, still does after calling `connection.close()`, and `set_autocommit(True)` raises `TransactionManagementError`.

**Impact:** a regression for users who never enable pooling. With `AUTOCOMMIT: False` or manual transaction management, closing a connection inside an atomic block makes that thread's connection wrapper unusable until the thread or process is replaced. The flags need to be reset on that exit path.

## 4. Medium: `DatabaseWrapper.ensure_role()` is removed and `ensure_timezone()` is no longer called on connect, so subclass overrides are silently skipped

**Priority:** Medium
**Location:** `django/db/backends/postgresql/base.py:362-408`

Before this change, `init_connection_state()` called `self.ensure_timezone()` and `self.ensure_role()`, so a custom backend derived from the PostgreSQL wrapper could override either one. The patch moves the logic to module-level functions, deletes the `ensure_role()` method, and has `_configure_connection()` call the functions directly. This applies without pooling too. An override is still a valid method but is never invoked, with no error or deprecation warning.

I confirmed it with a subclass overriding both methods and pooling disabled. Opening a connection called `['ensure_timezone', 'ensure_role']` on the base revision and `[]` on the review head.

**Impact:** a third-party or in-house backend that uses `ensure_role()` to pick a role dynamically (per tenant, or for ephemeral credentials) would silently run as the login role after upgrading, which may have broader privileges. These hooks are not documented as public API, which is why this is not rated higher. Keeping them as overridable methods that take the raw connection would serve both the pool callback and subclasses.

## 5. Medium: threads that end without closing their connection permanently consume pool slots

**Priority:** Medium
**Location:** `django/db/backends/postgresql/base.py:345-348` (`getconn()`) and `:385-399` (`_close()`, the only `putconn()`)

A pooled connection is returned only by an explicit `DatabaseWrapper.close()`. Django's connections are thread-local, and code outside the request cycle, such as a `threading.Thread` started from a view that uses the ORM, often exits without calling it. Previously the wrapper was garbage collected and psycopg closed the socket. Now the connection object is still collected, but the pool's count is never decremented, so the slot is lost for the life of the process.

I reproduced it by running six short threads in sequence, each making one query without closing, with a garbage collection after each. Without a pool all six succeed. With a pool of default size (4 connections) the first four succeed and the rest fail with `OperationalError: couldn't get a connection after 3.00 sec` (timeout shortened for the test).

**Impact:** with `"pool": True`, four such threads are enough to make every later database access in the process fail until it restarts. Nothing in the new documentation warns about this or about the default limit of four connections. Either return the connection when the wrapper is finalized, or document the requirement to close connections explicitly.

## 6. Low: the documentation says `pool` is ignored with psycopg2, but it raises `ImproperlyConfigured`

**Priority:** Low
**Location:** `docs/ref/databases.txt:270-271`

The new text says the option "is ignored with ``psycopg2``". `get_connection_params()` (`django/db/backends/postgresql/base.py:290-292`) raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")` instead. The added test asserts the exception even though it is named `test_connect_pool_setting_ignored_for_psycopg2`.

**Impact:** a project that follows the documentation and shares one settings file between psycopg2 and psycopg 3 environments cannot connect to the database under psycopg2. The documentation should state that the option is an error there.

## 7. Low: `"pool": {}` silently disables pooling

**Priority:** Low
**Location:** `django/db/backends/postgresql/base.py:204-206`

The documentation says `pool` may be a dict that is passed to `ConnectionPool`. The property tests `not pool_options`, so an empty dict, which is a valid set of "no overrides", is treated as disabled. I confirmed that `connection.pool` is `None` for `OPTIONS={"pool": {}}`, whereas `True`, which the code itself converts to `{}`, enables the pool.

**Impact:** someone who removes the last override from their pool dict, or builds it from optional environment variables, loses pooling with no error and goes back to one new connection per request. The check should distinguish `None` and `False` from an empty dict.

## What was checked

I read the full diff and traced it through `Atomic`, test database creation, cloning and destruction, the PostGIS wrapper, the `setting_changed` receivers, and the installed psycopg_pool 3.3.3 source.

No PostgreSQL server was available, so the PostgreSQL results come from the real psycopg 3.3.6 and psycopg_pool talking to a small local fixture that speaks the wire protocol and logs which database receives each statement. The added PostgreSQL tests were not run. The atomic-block regression was reproduced on SQLite against both revisions. The existing `backends`, `transactions` and `transaction_hooks` suites pass on SQLite at the review head, so they do not cover that regression.
