django/db/backends/postgresql/base.py:L208: 🔴 bug: A pool opened during discovery or `_nodb_cursor()` fallback survives `create_test_db()` changing `NAME`, so migrations and tests can run against the original database. Close the pool before switching `NAME` and use `NO_DB_ALIAS` for the fallback.

django/db/backends/postgresql/base.py:L101: 🔴 bug: With `assume_role`, `ops.compose_sql()` opens a Django cursor and waits for another checkout while the pool is still configuring its first connections. Checkout times out. Compose `SET ROLE` using `sql.Identifier` and the supplied raw `connection`.

django/db/backends/base/base.py:L274-277: 🔴 bug: Closing inside `atomic()` with autocommit disabled leaves `in_atomic_block` true after exit, so every later query raises `ProgrammingError` even on SQLite. Clear `in_atomic_block` on outermost exit in `Atomic.__exit__()` even when `closed_in_transaction` is true.

django/db/backends/postgresql/base.py:L200: 🔴 bug: Two `ConnectionHandler` instances using `default` for different databases share the first pool and send queries to the wrong database. Scope `_connection_pools` to the handler or include the effective connection settings in the cache key.

django/db/backends/postgresql/creation.py:L61: 🟡 risk: `run_checks()` can reopen the parent pool after cloning. Forked workers then reuse the parent database despite `setup_worker_connection()` changing `NAME`. Close parent connections and pools immediately before forking.

django/db/backends/postgresql/creation.py:L90: 🔴 bug: A pooled `TEST.MIRROR` keeps idle sessions on the primary test database because `teardown_databases()` only destroys the primary alias. PostgreSQL refuses `DROP DATABASE`. Close connections and pools for every alias sharing the database before dropping it.

django/db/backends/postgresql/creation.py:L89-91: 🔴 bug: `keepdb=True` skips `_destroy_test_db()`, leaving the test pool active after Django restores the original `NAME`. Close the pool in `destroy_test_db()` regardless of `keepdb`.

django/db/backends/postgresql/base.py:L404-405: 🟡 risk: A committed `SET TIME ZONE` survives `putconn()`, so the next request can read timestamps in the previous request’s time zone. Restore Django’s configured time zone on checkout or in the pool’s reset callback.

django/db/backends/postgresql/base.py:L228-233: 🔴 bug: Passing `check`, `configure`, `kwargs`, or `open` in `OPTIONS["pool"]` duplicates explicit keywords and raises `TypeError`. Chain supported callbacks and reject reserved options with a documented `ImproperlyConfigured` error.

django/db/backends/postgresql/base.py:L205: 🔴 bug: `OPTIONS["pool"] = {}` silently disables pooling despite the documented dictionary form. Treat only `None` and `False` as disabled and use the same check for psycopg2 and test skips.

docs/ref/databases.txt:L270-271: 🔴 bug: Enabling `pool` with psycopg2 raises `ImproperlyConfigured` despite the promise that it’s ignored. Document the psycopg 3 requirement and `CONN_MAX_AGE = 0`.

tests/backends/postgresql/tests.py:L241-245: 🟡 risk: The 100 ms timeout also covers opening the first two physical connections, so slow CI can fail before the exhaustion assertion. Use a normal startup timeout and patch `new_connection.pool.timeout` to `0.1` only around the third checkout.
