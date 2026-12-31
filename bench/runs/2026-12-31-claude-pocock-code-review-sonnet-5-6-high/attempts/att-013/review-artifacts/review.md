# Code review: `main...review-head` (django/django#17914, `fad334e1a9`)

Spec used: only the PR title and commit message, "Refs #33497 -- Added connection pool support for PostgreSQL." The text of ticket #33497 was not available, so the Spec axis mostly tests whether pooling works and keeps existing behaviour intact.

No PostgreSQL server was available. "Verified" under Spec means the reviewer ran the backend code with the installed `psycopg_pool` 3.3.3 and a fake connection class. I did not rerun those probes. I did confirm by reading the code the `assume_role` call path, the alias-only pool keying and the psycopg2 docs mismatch. The two axes overlap on those points and are left unmerged.

## Standards

### Documented-standard violations (hard)

**"we" in comments.** `docs/internals/contributing/writing-code/coding-style.txt` says: "Avoid use of "we" in comments".
- `django/db/backends/postgresql/base.py:225`: "Ensure we run in autocommit". Suggest "Ensure autocommit is on; Django sets it properly later."
- `django/db/backends/postgresql/base.py:236`: "Since we do not open the pool…". Suggest "Since the pool isn't opened during its init above…". The same line has the typo "it's" for "its".
- `tests/backends/postgresql/tests.py:28`: "but we cannot easily change the pool connections". Suggest "but the pool's connections can't easily be changed".

**Docs contradict the code** (`docs/ref/databases.txt:270-271`). The docs say the option "is ignored with ``psycopg2``", but `django/db/backends/postgresql/base.py:290-292` raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")`. The reviewer cites `submitting-patches.txt` (a new feature needs documentation, which has to describe it correctly).
- Why it matters: a psycopg2 user following the docs gets a startup failure.
- Fix: say the option requires psycopg 3 and raises otherwise. The test name `test_connect_pool_setting_ignored_for_psycopg2` (`tests/backends/postgresql/tests.py:349`) repeats the wrong claim, although it asserts the raise.

### Functional bugs (outside the standards axis, traced through the code)

**`assume_role` with a pool is broken** (`django/db/backends/postgresql/base.py:101`).
- The path is `_configure_connection` → `ensure_role` → `ops.compose_sql` → `mogrify(sql, params, self.connection)` → `DatabaseWrapper.cursor()`.
- When the pool runs `configure` on its worker thread, this goes through the Django wrapper, not the raw connection being configured. It either tries to open another pooled connection from inside `configure`, or fails thread-sharing validation if the wrapper is already connected.
- It also contradicts the method's own comment at `base.py:370-373`.
- Fix: compose the SQL with the raw `connection` argument.

**The `_nodb_cursor` fallback can use or poison the pool** (`django/db/backends/postgresql/base.py:529-536`).
- It builds a wrapper with a different `NAME` but the same `alias=self.alias`.
- `_connection_pools` is keyed only by alias, so the fallback either reuses the existing pool, ignoring the new `NAME`, or caches a pool for the fallback database under that alias.
- Fix: disable pooling for the fallback wrapper.

### Baseline smells (all judgement calls)

**Possible Mysterious Name / hidden side effect** (`django/db/backends/postgresql/base.py:362-364`). `ensure_timezone()` now starts with `self.close_pool()`. The name doesn't suggest that it destroys a pool shared by every thread on that alias. Consider doing the close in the `setting_changed` handler, or in a method named for that job.

**Possible Mysterious Name** (`django/db/backends/postgresql/base.py:89-103` and `362`). The new module-level `ensure_timezone` and `ensure_role` share names with a method, past or present. The `True` they return means "a commit is needed", which the names don't say.

**Possible Mysterious Name (shadowing)** (`tests/backends/postgresql/tests.py:248`). The local `connections = []` shadows the imported `django.db.connections`. Rename it to `wrappers` or `opened`.

**Possible Message Chains / reaching into private state** (`django/db/backends/postgresql/base.py:395`). `self.connection._pool.putconn(self.connection)` depends on a private psycopg_pool attribute. It would also raise `AttributeError` for a connection opened before pooling was switched on, because `_pool` is then `None`. Consider keeping the originating pool on the wrapper at `getconn()` time.

**Possible side-effecting accessor** (`django/db/backends/postgresql/base.py:243-246`). `close_pool()` tests `if self.pool:`, and that property creates a pool if none exists. Closing can therefore build a pool only to discard it, or raise `ImproperlyConfigured`. Fix: `pool = self._connection_pools.pop(self.alias, None)`, then close it if present.

**Possible Repeated Switches** (`django/db/backends/postgresql/base.py:345, 391, 404, 502`). Pooled and unpooled behaviour branches on `self.pool` in four places. This is tolerable at this size; no change is needed unless more branches appear.

**Possible Duplicated Code** (`tests/backends/postgresql/tests.py:237-347`). Most pool tests repeat the sequence `no_pool_connection(alias="default_pool")`, set `OPTIONS["pool"]`, `try/finally close_pool()`. A small context manager would hold it, and would also give cleanup to `test_cannot_open_new_connection_in_atomic_block` and `test_pooling_not_support_persistent_connections`, which have none.

The release note, `versionadded`, the test requirement, import ordering and the commit message format all conform.

## Spec

- **(a) Missing or partial:** nothing the one-line spec clearly requires is missing outright.
- **(b) Scope creep:** none worth reporting. The `ensure_connection()` guard in `django/db/backends/base/base.py` applies to all backends, but it supports the pool work.

### (c) Implemented but wrong

**1. Critical: the pool keeps its old database name, so tests can run against the real database** (`django/db/backends/postgresql/base.py:208-241`; `creation.py` has no `close_pool()` on the create or mirror paths)

> "Added connection pool support for PostgreSQL."

- **Cause:** `_connection_pools` is keyed only by alias, and `dbname` is fixed when the pool is built. `get_new_connection()` ignores `conn_params` when a pool is used.
- **Failure:** any query before `create_test_db()` (for example in `AppConfig.ready()`) builds a pool for the real database. `create_test_db()` calls `close()`, which only returns the connection, then changes `NAME`. `migrate` and the tests then run against the real database, including flushes.
- **Second route:** `_nodb_cursor()`'s fallback when `postgres` is unreachable (`base.py:529-540`) uses `alias=self.alias`. It builds a pool for the non-test database just before the test database name is set, and never closes it.
- **Same cause elsewhere:** `set_as_test_mirror()` and `setup_worker_connection()` also change `NAME` without resetting the pool.
- **Confidence:** high. Verified that after changing `NAME` from `prod` to `test_prod`, then `close()` and reconnect, the connection still goes to `prod`. The two routes above were traced through the code, not run end to end.
- **Fix:** key or invalidate pools on the connection parameters, or call `close_pool()` wherever `NAME` changes (create, mirror, worker setup, destroy). The `_nodb_cursor` fallback should bypass the pool.

**2. High: `assume_role` with `pool` can never connect** (`django/db/backends/postgresql/base.py:98-103, 369-383`; `configure=` at line 231)

> "Added connection pool support for PostgreSQL."

- **Failure:** `configure` runs in a pool worker thread. `ensure_role()` calls `ops.compose_sql()`, which calls `mogrify(..., self.connection)`, where `self.connection` is the Django wrapper, so it calls `wrapper.cursor()`.
  - If the wrapper is unconnected, the worker re-enters `connect()` and `getconn()`, waiting on the pool it is supposed to fill. The request times out.
  - If the wrapper is already connected, thread-sharing validation raises instead.
- **Why it matters:** an existing, supported option fails completely with pooling. It also contradicts the code's own comment at lines 370-373.
- **Confidence:** high. Verified: `OperationalError couldn't get a connection after 2.00 sec`, with the same error logged by the workers. The already-connected case is traced only.
- **Fix:** compose the SQL on the raw connection (`psycopg.sql` or `ClientCursor(connection).mogrify`), without touching the wrapper.

**3. Medium: pools are not safe across `fork()`** (`django/db/backends/postgresql/base.py:200, 345-348, 385-397`)

> "Added connection pool support for PostgreSQL."

- **Failure:** the pool is opened in a parent process (preload server, `multiprocessing`, possibly the parallel test runner if checks query after cloning), which then forks. The child inherits a pool marked open, with no worker threads and with the parent's sockets.
- **Result:** parent and child can share a socket, or `getconn()` times out because no worker fills the pool.
- **Regression from current behaviour:** the usual `connections.close_all()` before forking now only returns connections to the pool and no longer closes them.
- **Confidence:** high on the mechanism from library and code reading; not run.
- **Fix:** key pools by PID or reset `_connection_pools` with `os.register_at_fork`, and give callers a supported way to close pools.

**4. Medium: test database teardown leaves mirror-alias pools open** (`django/db/backends/postgresql/creation.py:89-91`)

> "Added connection pool support for PostgreSQL."

- **Failure:** `default` and a mirror alias both pool, and tests use both. Teardown closes only the pool for the destroying alias. The mirror's idle pooled connections stay open, so `DROP DATABASE` fails with "being accessed by other users".
- **Confidence:** medium-high; traced, not run.
- **Fix:** close every pool that points at the database being dropped.

**5. Low to medium: session state carries over between checkouts** (`django/db/backends/postgresql/base.py:228-234, 404`)

> "Added connection pool support for PostgreSQL."

- **Failure:** application code runs `SET search_path`, `SET statement_timeout`, `RESET ROLE` or similar. No `reset` callback is set, and role and time zone are applied only when the physical connection is first configured. The next request gets the altered session.
- **Why it matters:** today, with `CONN_MAX_AGE=0`, each request gets a fresh session. A leaked `RESET ROLE` is a privilege concern.
- **Confidence:** high from the code; it is partly inherent to pooling.
- **Fix:** reset session state and reapply role and time zone on return, or at least document it.

**6. Low: docs contradict the code** (`docs/ref/databases.txt:270-271` against `django/db/backends/postgresql/base.py:290-292`)

> "Added connection pool support for PostgreSQL."

- **Failure:** the docs say `pool` "is ignored with `psycopg2`", but `{"pool": True}` on psycopg2 raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")`.
- **Also undocumented:** the `CONN_MAX_AGE = 0` requirement and the need for `psycopg-pool>=3.2` (for `check=`).
- **Confidence:** high from reading the code.
- **Fix:** correct the sentence and document both constraints.

---

**Summary:** Standards has 11 findings (2 documented-standard violations, 2 functional bugs, 7 judgement calls); the worst is that `assume_role` breaks with pooling. Spec has 6 findings; the worst is that a pool keeps its old database name, so tests can run against and flush the real database.
