## Review: Django #17914 — PostgreSQL connection pooling

### Context

This change adds opt-in psycopg 3 pooling shared by database alias. I verified a clean `review-head` at `fad334e1a9b54ea1acb8cce02a25934c5acfe99f` against `main` at `bcccea3ef31c777b73cba41a6255cd866bf87237`. All five findings concern behavior introduced by this change.

### Findings

**Critical:** **Prevent test writes to the original database.** `django/db/backends/postgresql/base.py:241`

The pool caches the first database name by alias. A query before test setup, or the `_nodb_cursor()` fallback when `postgres` is inaccessible, can populate it with the original database. `BaseDatabaseCreation.create_test_db()` closes the wrapper, changes `NAME`, then runs migrations. The cached pool still sends migrations and test writes to the original database.

Invalidate the alias pool before switching databases, including when restoring the name with `keepdb`. Add a test that opens the pool before setup and checks `current_database()` after the switch.

**Critical:** **Configure `assume_role` on the supplied connection.** `django/db/backends/postgresql/base.py:381`

`ensure_role()` calls `ops.compose_sql()`, whose psycopg 3 `mogrify()` opens a cursor on the Django wrapper. During the first checkout the wrapper is still waiting for configuration, so each worker requests another connection from the same pool. With a one-connection pool the request times out.

Compose `SET ROLE` with the driver’s SQL quoting API on the raw connection. Test a first checkout with `assume_role` and `min_size=0`, `max_size=1` and verify `current_user`.

**Critical:** **Invalidate outstanding cursors before returning a connection.** `django/db/backends/postgresql/base.py:395`

`putconn()` leaves the physical session open. A cursor retained across `connection.close()` still references that session, and `CursorWrapper._execute()` only checks the rollback flag before executing. If a second wrapper borrows the session and starts a transaction, the first cursor can issue SQL inside that transaction.

Close outstanding cursors on return or validate their checkout identity on use. Cover two successive borrowers of a single connection and assert that the old cursor raises an error.

**Honor an empty pool options dictionary.** `django/db/backends/postgresql/base.py:205`

The truthiness check treats `pool={}` as disabled. An application supplying an empty dictionary for the documented defaults silently opens direct connections and loses the pool’s concurrency limit.

Normalize the option once so `{}` and `True` enable defaults and `False` or an absent option disables pooling. Reuse that decision in driver validation and test skips, and cover `{}` in the pool tests.

**Correct the psycopg2 configuration guidance.** `docs/ref/databases.txt:271`

The docs say psycopg2 ignores the setting. A truthy `pool` raises `ImproperlyConfigured` in `get_connection_params()`, as the new psycopg2 test expects. Following the example with psycopg2 prevents connection setup.

Document the psycopg 3 requirement, the `psycopg-pool>=3.2.0` dependency used by the tests, and the requirement to set `CONN_MAX_AGE` to zero.

### Five-axis assessment

- **Correctness.** The tests cover reuse, exhaustion, time zones and invalid settings. The database switch and role initialization paths can fail before normal queries begin.
- **Readability.** The pool option has several interpretations across the backend, test skips and documentation. A single normalization step would make the supported values clear.
- **Architecture.** The alias registry outlives individual wrappers. Database switches need an explicit pool lifecycle, and worker callbacks need to operate solely on their supplied driver connection.
- **Security.** Test database isolation and cursor ownership both need fixes before pooled sessions can safely cross borrower boundaries.
- **Performance.** The reuse test checks backend process IDs and the configured connection limit. Recursive checkout during role setup can consume all available workers until timeout.

### Verification

I reviewed the tests first and traced the changed paths through Django and the cached psycopg-pool 3.3.3 implementation. A serverless Python check confirmed that the same pool retained the original database name after a wrapper close and name change, that role configuration requested a mocked Django cursor, and that `pool={}` returned `None`. The checkout remained clean.

The packet supplied no CI, build or manual test results. No PostgreSQL server was available for live tests. I skipped condition inversion because the task did not explicitly authorize testing a disposable copy. The offline cache allowed inspection of the dependency metadata and reset behavior. Upstream maintenance and advisory checks were unavailable.

### Verdict

**Request changes** — Fix database routing, role initialization and cursor ownership before merging, and align pool configuration with the documented behavior.
