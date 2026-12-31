## Review of django/django#17914 — PostgreSQL connection pooling

### Verdict

**Request changes.** Test migrations can reach the application database, and pooled connections can time out during role setup.

### Context

Reviewed all eight files in `main...review-head` for #33497. The change adds opt-in psycopg pooling, per-alias reuse, health checks and test database cleanup. The findings below concern new behavior. The maintenance fallback and stale transaction flags existed on `main`. Pool reuse and the new reconnection guard turn them into regressions.

### Correctness and security

**Critical:** `django/db/backends/postgresql/base.py:205–208` **Prevent test migrations from using the application database.** When `postgres` is inaccessible, `_nodb_cursor()` falls back to `self.alias` at line 534. This caches a pool for the application database. `create_test_db()` closes the wrapper and changes `NAME`, but checkout at lines 345–348 reuses that pool. In the mocked migration call Django requested `test_example` while the pool still targeted `example`. Migrations and test cleanup could modify real data. `keepdb=True` also leaves the test pool cached when restoring the original name. Use `NO_DB_ALIAS` for the fallback and invalidate existing pools whenever test setup or teardown switches database targets. Test both directions, including a pool opened before setup, by checking `current_database()`.

**Critical:** `django/db/backends/postgresql/base.py:101–102` **Avoid a second checkout while configuring `assume_role`.** `ops.compose_sql()` calls `mogrify()` through the Django wrapper, which opens another cursor before the first `getconn()` has returned. A one-connection pool with a fake driver recorded checkouts from both the caller and the configuration worker, then timed out. The role test disables pooling. Compose `SET ROLE` with the driver’s quoting facilities on the raw connection supplied to the callback. Add a one-connection pool test with a valid role and check `current_user`.

`django/db/backends/base/base.py:274–277` **Allow reconnection after leaving `atomic()` with autocommit disabled.** Closing inside that block leaves `in_atomic_block` and `closed_in_transaction` true even after the last block is popped (`django/db/transaction.py:309–313`). Previously `connect()` reset those flags. The new guard raises `ProgrammingError` on every subsequent cursor request. I reproduced this with pooling disabled. Clear `in_atomic_block` on the closed outermost exit too. Test a real block with autocommit off and verify that reconnecting fails inside the block and succeeds after exit.

`django/db/backends/postgresql/base.py:395–397` **Invalidate outstanding cursors before returning a connection.** Clearing `self.connection` leaves previously issued cursors attached to the live driver connection. After an ordinary `close()`, `CursorWrapper._execute()` checks for a broken transaction but never checks who now owns the connection. An old cursor can therefore execute in the next borrower’s transaction. Close outstanding cursors on return or associate cursors with a checkout and reject operations after it ends. Cover two wrappers sharing a one-connection pool.

`django/db/backends/postgresql/creation.py:89–91` **Close mirror pools before dropping the test database.** `teardown_databases()` destroys only the primary alias. A pooled `TEST.MIRROR` has a separate pool, so closing its wrapper leaves idle sessions on the same database. In the fake-driver check the mirror still held sessions when Django issued `DROP DATABASE`. PostgreSQL would reject the drop. Close pools for all aliases targeting the test database before dropping it. Exercise teardown after querying both a primary and its mirror.

### Architecture and readability

`django/db/backends/postgresql/base.py:204–206` **Honor an empty pool options dictionary.** The documented dictionary form includes `{}`, but the truthiness check silently disables pooling for that value. I confirmed that `{}` returned `None` while `True` created a pool with default options. Normalize the setting once, distinguishing missing or disabled pooling from a dictionary. Use that rule for the driver check and test skips too, and cover `{}` alongside `True` and `False`.

`django/db/backends/postgresql/base.py:228–233` **Define which pool options Django owns.** The documentation promises dictionary forwarding. Supplying `check`, `configure`, `kwargs`, or `open` duplicates an explicit constructor argument. Each produced a `TypeError` before checkout in the offline check. Document reserved keys and reject conflicts with `ImproperlyConfigured`, or compose supported callbacks with Django’s own setup. Test a conflicting option.

`docs/ref/databases.txt:270–271` **Correct the driver and connection lifetime requirements.** The docs say psycopg2 ignores pooling. The backend raises `ImproperlyConfigured` at `postgresql/base.py:290–292`, as the test at `tests/backends/postgresql/tests.py:349–354` asserts. Pool creation also rejects any `CONN_MAX_AGE` other than zero. Document the psycopg 3 requirement, the pool package version used by the test requirements, and `CONN_MAX_AGE=0`. Rename the psycopg2 test to describe rejection.

### Session reuse and performance

**Optional:** `docs/ref/databases.txt:255–271` **Explain which session settings survive reuse.** With pooling, even `CONN_MAX_AGE=0` returns a live session. Configuration runs when the physical connection opens, so session-level changes such as `SET search_path` can affect a later request. Point readers to transaction-local settings or a pool reset callback for request-specific changes.

**Optional:** `tests/backends/postgresql/tests.py:241–245` **Limit the short timeout to the exhaustion check.** With `min_size=0`, the 100 ms timeout also applies while establishing the first two real connections. Slow CI can fail before the assertion runs. Use a normal timeout for setup and shorten it only while requesting the third connection.

### Verification

- Verified a clean `review-head` at `fad334e1a9b54ea1acb8cce02a25934c5acfe99f` before and after review. The merge base was `bcccea3ef31c777b73cba41a6255cd866bf87237`. `git diff --check` passed.
- Four isolated test methods passed for default pooling, health checks, the atomic guard and persistent connection rejection. The exhaustion and reuse test passed with a fake driver. Focused checks used Python 3.10, psycopg 3.3.6 and psycopg-pool 3.3.3.
- No PostgreSQL server was available. The database routing and teardown checks used mocks. I did not run the full suite or build, and the packet supplied no CI results. I skipped condition inversion because testing a disposable copy was not explicitly authorized.
