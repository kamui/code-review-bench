## Review: django/django#17914 — PostgreSQL connection pooling

**Verdict — Request changes.** A cached pool can send test migrations to the application database, and pooled role initialization can stall checkout.

### Context

The change adds optional psycopg connection pooling for PostgreSQL. I reviewed all eight files in `main...review-head`. All four findings concern behavior or documentation introduced by this change.

### Findings

**Critical:** **Invalidate the pool when switching to the test database.** `django/db/backends/postgresql/base.py:208` — If an application startup query opens the pool before test setup, `create_test_db()` returns the connection to that pool, changes `NAME`, then calls `migrate`. The alias still resolves to the original pool. In a mocked run at the migration boundary, the wrapper targeted `test_app` while the same pool still targeted `app`. Migrations and test writes can therefore reach the application database. The new clone and destroy hooks run too late, and `--keepdb` skips `_destroy_test_db()` when restoring the original name. Close and evict the old pool before switching database names, including mirror setup and restoration with `--keepdb`. Add a regression test that initializes the pool before setup and checks the database selected for migration.

**Critical:** **Configure `assume_role` using the supplied psycopg connection.** `django/db/backends/postgresql/base.py:381` — `ensure_role()` calls `ops.compose_sql()`, which passes the Django wrapper to `mogrify()`. That opens a wrapper cursor while the pool worker is still configuring the first connection. With `min_size=1` and `max_size=1`, the worker waits for the very connection it must finish configuring, so checkout times out. The existing role test now disables pooling. Compose `SET ROLE` with psycopg’s SQL quoting on the raw connection passed to the callback. Add a single-connection pool test that verifies `CURRENT_USER`.

**Keep the fallback maintenance connection out of the application pool.** `django/db/backends/postgresql/base.py:205` — When access to `postgres` fails, `_nodb_cursor()` can select another alias’s database but constructs the fallback wrapper with `self.alias` at line 534. The new pool lookup excludes only `NO_DB_ALIAS`. An existing pool can therefore override the selected fallback database, or the fallback can populate the application alias’s pool with the wrong database. During cloning, this can also reopen connections to the template immediately after `close_pool()`. Give the fallback wrapper `NO_DB_ALIAS` as well. Exercise the fallback with pooling enabled and verify that it leaves the application pool untouched.

**Align the pooling instructions with backend validation.** `docs/ref/databases.txt:270` — The docs say psycopg2 ignores `pool`, but `get_connection_params()` raises `ImproperlyConfigured` for a truthy value, as the new psycopg2 test expects. The example also fails for readers using a nonzero or unlimited `CONN_MAX_AGE`. Document the psycopg 3 requirement, the `psycopg-pool>=3.2.0` minimum used by the test requirements, and `CONN_MAX_AGE=0`. Rename the psycopg2 test to describe rejection.

### Five-axis assessment

- **Correctness** — The tests cover checkout, reuse, exhaustion and configuration errors. They miss database switches with an existing pool and role setup inside a worker.
- **Readability** — The callback comment warns against wrapper access, but passing `self.ops` hides that access inside SQL composition.
- **Architecture** — The PostgreSQL backend owns the pool. Its lifetime needs to follow database settings across test setup and teardown.
- **Security** — The database selection error crosses the boundary between test and application data. I found no new SQL injection path in the changed statements.
- **Performance** — Reuse avoids repeated connection setup. Recursive checkout during role configuration can exhaust even a single-worker pool.

### Verification

I confirmed a clean `review-head` at `fad334e1a9b54ea1acb8cce02a25934c5acfe99f` before and after review. `git diff --check main...review-head` passed. Offline Python checks with psycopg 3.3.6 and psycopg-pool 3.3.3 reproduced the stale pool at the mocked migration boundary and confirmed that the role callback requested a Django wrapper cursor.

No PostgreSQL server was available for live tests. The execution policy did not explicitly permit testing a disposable copy, so I skipped condition inversion. The packet supplied no build or test results. I could not verify dependency advisories offline.
