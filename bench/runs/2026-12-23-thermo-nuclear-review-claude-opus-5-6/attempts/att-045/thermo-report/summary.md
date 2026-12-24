# Review of django/django#17914: connection pool support for PostgreSQL

Reviewed range: `bcccea3ef31c777b73cba41a6255cd866bf87237..fad334e1a9b54ea1acb8cce02a25934c5acfe99f`.

There are seven actionable findings: two high, three medium and two low. The two high ones should be fixed before merging. One can send test runs to the production database, and the other makes `assume_role` unusable with a pool. Most of the problems need the new option turned on, but the subclass hook change affects existing backends with pooling off.

## [High] With pooling enabled, the test runner can migrate and flush the production database

`django/db/backends/postgresql/base.py:205-241` (with `django/db/backends/postgresql/creation.py:57-61` and `:89-91`, the only places creation code closes the pool).

Pools are cached per alias in the class-level `_connection_pools`, and the connection parameters, including `dbname`, are frozen when the pool is created. `BaseDatabaseCreation.create_test_db()` switches to the test database by calling `self.connection.close()` and then changing `settings_dict["NAME"]` (`django/db/backends/base/creation.py:64-66`). That used to be enough because the next connect re-read `NAME`. With a pool, `close()` only returns the connection, and the existing pool keeps handing out connections to the original database. This patch closes the pool when cloning and destroying, but not when creating.

Two ordinary routes leave a production pool in place at that point. First, Django does it itself: when the role cannot connect to the `postgres` database, the fallback in `_nodb_cursor()` builds a wrapper with `alias=self.alias` and the production `NAME`, which creates the pool for `default`. Second, any query made before test setup (in `AppConfig.ready()` or at import time) does the same.

I ran the real `create_test_db()` against a fake PostgreSQL server that records the database of each session, with `call_command` stubbed to issue a marker query. In both cases the unpooled run sent the `migrate` marker to `test_prod`; the pooled run sent it to `prod`, while `settings_dict["NAME"]` said `test_prod`. The tests then run on that same pool, so `TransactionTestCase` flushes would truncate production tables. The pool should be closed whenever `NAME` changes, or keyed on the connection parameters.

## [High] `assume_role` combined with `pool` never produces a connection

`django/db/backends/postgresql/base.py:98-104`, called from `_configure_connection()` at `:369-383`.

The pool runs `_configure_connection` in a background worker thread. `ensure_role()` calls `ops.compose_sql()`, which is `mogrify(sql, params, self.connection)` (`django/db/backends/postgresql/operations.py:192-193`), where `self.connection` is the Django `DatabaseWrapper`, not the raw connection being configured. `mogrify()` opens a cursor on that wrapper. The wrapper is still waiting for its first connection, so the worker re-enters `ensure_connection()`, `connect()` and `pool.getconn()` and waits on the pool it is supposed to be filling. This is exactly the access to `self` that the comment in `_configure_connection()` warns against. If the wrapper does already hold a connection, the cross-thread access is rejected by `validate_thread_sharing()` instead.

I reproduced it with `OPTIONS={"pool": {...}, "assume_role": "app_role"}` against a fake server. A stack dump showed the worker in `ensure_role -> compose_sql -> mogrify -> cursor -> connect -> getconn`, no `SET ROLE` ever reached the server, and the caller failed with `OperationalError: couldn't get a connection after 6.00 sec` (30 seconds with the default timeout). The same configuration without `pool` works. Every query fails for anyone using both documented options. No test covers the combination; the existing role test was changed to bypass the pool. The SQL should be composed against the raw connection passed in.

## [Medium] Closing connections before a fork no longer protects child processes

`django/db/backends/postgresql/base.py:385-399` and `:200`.

Before this change, `connections.close_all()` really closed the sockets, so calling it before forking was a sound way to keep children from sharing a connection. With a pool, `_close()` only calls `putconn()`, so the sockets stay open in `_connection_pools`, which the child inherits. Nothing resets the pool in the child: `pool.open()` is a no-op because the copied object is already marked open, and its worker threads do not exist after the fork.

I ran a parent that did one query, called `connections.close_all()` and then forked two children. With pooling, both children and the parent were served the same backend session (PID 100). Without pooling each process got its own session. Once a child had used up the inherited connections, further checkouts failed with `PoolTimeout`, since no worker thread is left to open more. In a preloading or prefork server whose master touches the database, concurrent processes would therefore write to the same socket, which can corrupt the protocol stream or mix results and transactions between requests, and then stall. The new documentation does not mention this, and `close_pool()` is undocumented. The pool should be discarded when the process ID changes (without closing the parent's sockets), or the limitation and the required call documented.

## [Medium] Backend subclasses that override `ensure_timezone()` or `ensure_role()` are silently bypassed, even without pooling

`django/db/backends/postgresql/base.py:361-383` and `:401-408`.

Previously `init_connection_state()` called `self.ensure_timezone()` and `self.ensure_role()`, so a backend derived from the PostgreSQL one could override either. `ensure_timezone()` is a hook declared on `BaseDatabaseWrapper`. Now `_configure_connection()` calls module-level functions directly, and the `ensure_role()` method no longer exists. Overrides are not called and no error or deprecation warning is raised.

I connected through a subclass overriding both methods, with pooling off. Neither override ran, and the server received the stock `set_config('TimeZone', ...)` and `SET ROLE` statements. A backend that overrides `ensure_role()` to choose a role dynamically (per tenant, for example) would run with the login role or the static role after upgrading, which can mean wrong object ownership or broader privileges than intended. A backend that suppresses the time zone statement for a server or proxy that rejects it would start failing to connect. This affects users who never enable the new option, and the release notes do not mention it. Keeping overridable methods that take the raw connection would preserve the extension point.

## [Medium] Test database teardown fails when a mirror or duplicate alias also uses a pool

`django/db/backends/postgresql/creation.py:89-91`.

`_destroy_test_db()` closes only the pool belonging to the alias being destroyed. Aliases configured with `TEST: {"MIRROR": "default"}`, or that resolve to the same database, have their own pool open on the same test database. `teardown_databases()` never calls `destroy_test_db()` for them. Without pooling this works because `TestCase.tearDownClass()` closes every alias's connection; with pooling that only returns the connections to the still-open pool.

I ran `setup_databases()`, one query per alias, the `tearDownClass()` close loop and `teardown_databases()` with a `default` plus mirrored `replica` configuration. When `DROP DATABASE "test_prod"` was issued, the unpooled run had no other sessions on that database and the pooled run had 4, all from the replica's pool. PostgreSQL refuses to drop a database with other sessions, so a primary/replica project would see its test run end in an error and leave the test database behind. My fake server does not enforce that refusal; the 4 open sessions are what I observed. Teardown needs to close the pools of all aliases that point at the database.

## [Low] Valid-looking `pool` dictionaries are silently ignored or raise `TypeError`

`django/db/backends/postgresql/base.py:204-234`, documented at `docs/ref/databases.txt:255-258`.

The documentation says a dictionary is passed to `ConnectionPool`. An empty dictionary, the natural spelling for "pool with default settings", fails the `not pool_options` test, so pooling is silently off; I confirmed that `"pool": {}` gives `connection.pool is None`. Dictionaries containing `check`, `configure`, `open` or `kwargs`, all real `ConnectionPool` arguments, collide with the keywords Django passes and raise `TypeError: ... got multiple values for keyword argument`. I confirmed all four. A user supplying a custom `check` gets that raw error on first database access. Disabling only on `None` or `False`, and either merging these keys or rejecting them with `ImproperlyConfigured`, would fix it.

## [Low] The documentation says `pool` is ignored with psycopg2, but it raises

`docs/ref/databases.txt:270-271`.

The new text says the option "is ignored with `psycopg2`". `get_connection_params()` raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")` instead (`django/db/backends/postgresql/base.py:290-292`), and the new psycopg2 test asserts that exception despite being named `test_connect_pool_setting_ignored_for_psycopg2`. Someone sharing settings between psycopg2 and psycopg 3 environments on the strength of this sentence would find that every psycopg2 connection fails. The documentation should state that psycopg 3 is required.

## How this was checked

No PostgreSQL server was available, so the new live pool tests were not run. I reproduced the behaviour above with the installed psycopg 3.3.6 and psycopg_pool 3.3.3 against a small local server that speaks enough of the PostgreSQL protocol to record sessions and queries. The psycopg2 behaviour was read from the code, not run. The `backends`, `transactions` and `transaction_hooks` test suites pass on SQLite, with 115 tests skipped.

I also traced the new check in `ensure_connection()`, closing inside and leaving atomic blocks, autocommit and isolation-level handling on reused connections, and the PostGIS and `contrib.postgres` type registration, and found no further actionable problems there.
