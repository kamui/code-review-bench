# Code review: `main...review-head` (django/django#17914)

One commit reviewed: `fad334e1a9` "Refs #33497 -- Added connection pool support for PostgreSQL."

**Spec source.** The text of ticket #33497 is not in the packet. The Spec axis therefore used:
- **S1:** the PR title and commit message.
- **S2, S3:** the new "Connection pool" section in `docs/ref/databases.txt`.
- **S4:** the release note.
- **S5:** the existing PostgreSQL and persistent-connection documentation, which must keep holding.

**Verification.** No PostgreSQL server was available, so nothing ran against a live database. Spec findings were reproduced with the real `psycopg_pool` 3.3.3 and fake connections unless stated otherwise. Spec finding 3 was reproduced on real SQLite, on both `main` and `review-head`.

## Standards

1. **New `assume_role` + pool path is untested, and it breaks its own stated constraint**
   - **Location:** `django/db/backends/postgresql/base.py:98-104`, `369-383`; missing test in `tests/backends/postgresql/tests.py`
   - **Classification:** hard violation (missing test)
   - **Standard:** `submitting-patches.txt`, New Features: "Are there tests to "exercise" all of the new code?"
   - **Hunk:**
     ```python
     # psycopg pool itself after a connection is opened. Make sure that
     # whatever is done here does not access anything on self aside from
     # variables.
     ...
     commit_role = ensure_role(connection, self.ops, role_name)
     ```
   - **Why it matters:** `ensure_role()` calls `ops.compose_sql()`, which is `mogrify(sql, params, self.connection)` (`operations.py:192-193`). That `self.connection` is the Django wrapper, not the raw connection passed in, so the pool's configure callback re-enters the wrapper while the pool is still building the connection. With a mock raw connection, `_configure_connection()` did call `wrapper.cursor()`. The only `assume_role` test (`tests.py:395`) now uses `no_pool_connection()`, so nothing covers this.
   - **Fix:** compose the SQL against the raw connection, e.g. `mogrify(sql, params, connection)`, and add a pooled `assume_role` test.

2. **Docs say the option is ignored with `psycopg2`, but the code raises**
   - **Location:** `docs/ref/databases.txt:270-271`; `tests/backends/postgresql/tests.py:349`; code at `django/db/backends/postgresql/base.py:290-292`
   - **Classification:** hard violation (the feature documentation is wrong)
   - **Standard:** `submitting-patches.txt`, New Features: "Is there documentation for the feature…". A statement the code contradicts doesn't meet that.
   - **Hunks:**
     ```rst
     and is ignored with ``psycopg2``.
     ```
     ```python
     raise ImproperlyConfigured("Database pooling requires psycopg >= 3")
     ```
     ```python
     def test_connect_pool_setting_ignored_for_psycopg2(self):
     ```
   - **Why it matters:** a `psycopg2` user following the docs gets `ImproperlyConfigured`. The test name repeats the wrong claim while asserting the error (also a possible **Mysterious Name**).
   - **Fix:** document that `psycopg` 3 is required and that an error is raised otherwise. Rename the test, e.g. `test_connect_pool_requires_psycopg3`.

3. **`assertRaises` used instead of `assertRaisesMessage`**
   - **Location:** `tests/backends/postgresql/tests.py:261`
   - **Classification:** hard violation (minor)
   - **Standard:** `coding-style.txt`, Python style: "In tests, use `assertRaisesMessage` … instead of `assertRaises` … so you can check the exception or warning message."
   - **Hunk:** `with self.assertRaises(PoolTimeout):`
   - **Why it matters:** `psycopg_pool` raises `PoolTimeout` for several reasons, including incomplete pool initialization, so the type alone doesn't prove exhaustion.
   - **Fix:** use `assertRaisesMessage(PoolTimeout, "couldn't get a connection after")`. Not wanting to depend on third-party wording would be a defensible exception.

4. **"We" used in new comments**
   - **Location:** `django/db/backends/postgresql/base.py:225`, `236`; `tests/backends/postgresql/tests.py:27-28`
   - **Classification:** hard violation (minor)
   - **Standard:** `coding-style.txt`, Python style: "Avoid use of "we" in comments, e.g. "Loop over" rather than "We loop over"."
   - **Hunks:**
     ```python
     # Ensure we run in autocommit, Django properly sets it later on.
     # parallel. Since we do not open the pool during it's init above,
     # of a hack, but we cannot easily change the pool connections.
     ```
   - **Fix:** reword, e.g. "Ensure autocommit is on; Django sets the final value later." and "Since the pool isn't opened during its init above". The second also fixes the "it's" → "its" typo.

5. **Other new branches have no tests**
   - **Location:** `django/db/backends/postgresql/base.py:217-222` (missing `psycopg_pool`), `490-491` (`is_usable()` with no connection), `501-505` (`close_if_health_check_failed()`)
   - **Classification:** judgement call on extent
   - **Standard:** same test rule as item 1
   - **Why it matters:** no new test targets these branches directly. Two existing health-check tests are also skipped when pooling is on (`features.py:97-107`).
   - **Fix:** add tests. The first two need only a mock or an unconnected wrapper.

6. **Incompatibility with persistent connections is undocumented**
   - **Location:** `docs/ref/databases.txt:248-271`; code at `django/db/backends/postgresql/base.py:209-212`
   - **Classification:** judgement call
   - **Standard:** `submitting-patches.txt`, New Features (documentation)
   - **Hunk:** `"Pooling doesn't support persistent connections."`
   - **Why it matters:** projects with a non-zero `CONN_MAX_AGE` get `ImproperlyConfigured` on enabling the pool. The docs also omit that `CONN_HEALTH_CHECKS` controls the pool's check.
   - **Fix:** add a sentence linking the `CONN_MAX_AGE` and `CONN_HEALTH_CHECKS` settings.

7. **Inconsistent return statements**
   - **Location:** `django/db/backends/postgresql/base.py:385-399`, `501-505`
   - **Classification:** judgement call (the repo calls PEP 8 "only a guide")
   - **Standard:** `coding-style.txt`: "Unless otherwise specified, follow PEP 8". PEP 8 asks that either all returns in a function return an expression or none do.
   - **Hunk:**
     ```python
         return
     return super().close_if_health_check_failed()
     ```
   - **Fix:** drop `return` before the `super()` call; its value is always `None`. `_close()` mixes styles too, though its `return self.connection.close()` mirrors the base class.

8. **Possible Mysterious Name: `pool` and `ensure_timezone()` hide side effects**
   - **Location:** `django/db/backends/postgresql/base.py:202-246`, `362-367`
   - **Classification:** judgement call (baseline smell)
   - **Hunk:**
     ```python
     def close_pool(self):
         if self.pool:
             self.pool.close()
     ```
   - **Why it matters:** `pool` reads like an attribute but validates settings, imports a package and builds a pool. So `close_pool()` constructs a pool just to close it when none exists (confirmed: one `ConnectionPool` built). `ensure_timezone()` now also closes the alias's pool, which the base docstring doesn't mention, and it shares its name with the new module-level function.
   - **Fix:** have `close_pool()` use `self._connection_pools.pop(self.alias, None)`, and give the module helpers distinct names.

9. **Possible Repeated Switches: `if self.pool`**
   - **Location:** `django/db/backends/postgresql/base.py:244`, `345`, `391`, `404`, `502`
   - **Classification:** judgement call (baseline smell, weak)
   - **Hunk:** `if self.connection is not None and not self.pool:`
   - **Why it matters:** five methods each re-decide pooled versus direct, so any lifecycle change must visit all of them.
   - **Fix:** possibly gather acquire and release into one helper pair. The branches are short.

10. **Possible Message Chain into a private attribute**
    - **Location:** `django/db/backends/postgresql/base.py:392-395`
    - **Classification:** judgement call (baseline smell)
    - **Hunk:** `self.connection._pool.putconn(self.connection)`
    - **Why it matters:** production code relies on `psycopg_pool`'s private `_pool`, and the comment calls it "a workaround for tests". `tests/requirements/postgres.txt` has no upper version bound.
    - **Fix:** store the originating pool on the wrapper at `getconn()` time.

11. **Misleading comment on health checks**
    - **Location:** `django/db/backends/postgresql/base.py:503`
    - **Classification:** judgement call (closest smell: Mysterious Name)
    - **Hunk:** `# The pool only returns healthy connections.`
    - **Why it matters:** `check` is `None` unless `CONN_HEALTH_CHECKS` is on (line 232), and that setting defaults to `False`.
    - **Fix:** "The pool performs health checks itself when CONN_HEALTH_CHECKS is enabled."

12. **Possible Mysterious Name: local `connections` shadows the import**
    - **Location:** `tests/backends/postgresql/tests.py:248` (import at line 13)
    - **Classification:** judgement call (baseline smell)
    - **Hunk:** `connections = []`
    - **Fix:** rename to `opened_connections`.

**Checked and clean:** the release note, `versionadded` annotation, commit message form and line wrapping. `black`, `isort`, `flake8`, `blacken-docs` and the docs build were not run because they aren't installed.

## Spec

1. **`assume_role` combined with `pool` never yields a usable connection**
   - **Location:** `django/db/backends/postgresql/base.py:98-104`, `369-383`, via `django/db/backends/postgresql/operations.py:192-193`
   - **Category:** (c) implemented but wrong
   - **Spec:** S5, "Role": "If you need to use a different role for database connections than the role use to establish the connection, set it in the OPTIONS part of your database configuration". S2: "or to True to use the ConnectionPool defaults".
   - **Scenario:** `OPTIONS = {"pool": True, "assume_role": "app"}`. The pool's worker thread runs `_configure_connection()`, `ensure_role()` and `ops.compose_sql()`, which opens a cursor on the Django `DatabaseWrapper` rather than on the raw connection being configured. The wrapper has no connection yet, because the main thread is waiting in `getconn()`, so the worker calls `getconn()` on the same pool. Every worker blocks and the request fails with `OperationalError: couldn't get a connection after N sec`.
   - **Why it matters:** a documented option is completely broken with pooling. Each query hangs for the pool timeout (30s by default) and then fails.
   - **Verified:** reproduced with `min_size` 0 and 4; a stack trace shows the workers re-entering `connect()`. `test_connect_role` uses `no_pool_connection()`, so the tests don't cover this.
   - **Fix:** compose the SQL against the raw connection, e.g. `mogrify("SET ROLE %s", [role_name], connection)`, and add a pooled role test.

2. **A pool opened before test-database creation stays on the original database, so tests run against it**
   - **Location:** `django/db/backends/postgresql/base.py:202-241` (pool cached by alias with fixed connection parameters), `529-540` (fallback wrapper reuses `alias=self.alias`); `django/db/backends/postgresql/creation.py:57-91` closes the pool only on clone and destroy
   - **Category:** (c) implemented but wrong
   - **Spec:** S1: "Added connection pool support for PostgreSQL." S5, "PostgreSQL connection settings": "The PostgreSQL backend passes the content of OPTIONS as keyword arguments to the connection constructor". By extension, connections must follow the current settings, including `NAME`.
   - **Scenario:** `create_test_db()` (`django/db/backends/base/creation.py:62-99`) closes the connection and changes `NAME` to `test_…`, but never closes the pool. `migrate`, `createcachetable` and the tests then use the old pool. There are two triggers:
     - **No accessible `postgres` database.** `_nodb_cursor()` falls back to a wrapper with the real `NAME` and the real alias, which caches a pool for the production database.
     - **Any query before test setup**, such as at import time or in `AppConfig.ready()`.
   - **Why it matters:** migrations, fixtures and `TransactionTestCase` flushes would hit the real database. That is a data-loss risk.
   - **Verified:** both triggers reproduced. `settings_dict["NAME"]` was `test_prod`, but `migrate` and `createcachetable` ran on `prod`. The same early-query run without a pool used `test_prod`. Related: `setup_worker_connection()` (`base/creation.py:377-384`) also changes `NAME` without closing the pool, but that was not reproduced end to end.
   - **Fix:** call `close_pool()` whenever `NAME` changes (create, mirror, worker setup), and never pool the `_nodb_cursor()` fallback wrapper.

3. **The new guard in the base wrapper permanently wedges connections when `AUTOCOMMIT` is `False`, on every backend**
   - **Location:** `django/db/backends/base/base.py:274-277`, interacting with `django/db/transaction.py:309-313`
   - **Category:** (c) implemented but wrong, and (b) not asked for: a shared-backend behaviour change made for a PostgreSQL-only feature
   - **Spec:** S5, "Persistent connections": "Django automatically opens a connection to the database whenever it needs one and doesn't have one already — either because this is the first connection, or because the previous connection was closed."
   - **Scenario:** with `AUTOCOMMIT: False` and no pool, the connection is closed inside `atomic()`. On exit, `Atomic.__exit__` sets `connection.connection = None` but leaves `in_atomic_block` and `closed_in_transaction` as `True`, relying on the next `connect()` to reset them. The guard now raises before `connect()` runs. Every later query on that thread raises `ProgrammingError: Cannot open a new connection in an atomic block.`, even though no atomic block is active.
   - **Why it matters:** this is a regression for users who never enabled pooling, including on SQLite, MySQL and Oracle.
   - **Verified:** run on real SQLite against both trees. `main` recovers. `review-head` fails every time, even after `close_old_connections()`. With `AUTOCOMMIT: True` both work.
   - **Fix:** reset `in_atomic_block` and `closed_in_transaction` in the autocommit-disabled exit branch, or move the guard into the pooled PostgreSQL path. Add a test.

4. **`pool` is not ignored with psycopg2; it raises**
   - **Location:** `django/db/backends/postgresql/base.py:290-292`; `docs/ref/databases.txt:270-271`
   - **Category:** (c) implemented but wrong
   - **Spec:** S3: "This option requires psycopg[pool] or psycopg-pool to be installed and is ignored with psycopg2."
   - **Scenario:** psycopg2 with `"pool": True` raises `ImproperlyConfigured: Database pooling requires psycopg >= 3` on the first connection. `test_connect_pool_setting_ignored_for_psycopg2` asserts that exception.
   - **Why it matters:** the code and docs directly contradict each other, and settings shared across both drivers break.
   - **Verified:** by source, and by a run with `is_psycopg3` patched to `False`. psycopg2 itself was not installed.
   - **Fix:** choose one behaviour. Either correct the docs and test name (a loud error is arguably better), or drop the option silently and have `pool` return `None` on psycopg2.

5. **The `pool` dict is not faithfully passed to `ConnectionPool`**
   - **Location:** `django/db/backends/postgresql/base.py:204-206`, `228-234`
   - **Category:** (c) implemented but wrong
   - **Spec:** S2: "set "pool" in the OPTIONS part of your database configuration in DATABASES to be a dict to be passed to psycopg_pool.ConnectionPool".
   - **Scenario:** `"pool": {}` is falsy, so pooling is silently disabled, although an empty dict should mean "use the defaults". Putting `check`, `configure`, `open` or `kwargs` in the dict raises `TypeError: … got multiple values for keyword argument …`.
   - **Why it matters:** the docs promise a pass-through and mention no reserved keys. `check` is the likeliest one for users to set.
   - **Verified:** all five cases reproduced.
   - **Fix:** treat only `None` and `False` as disabled. Let users override `check`. Chain or reject `configure`, `open` and `kwargs` with a clear `ImproperlyConfigured`, and document it.

6. **With default settings, one worker can hit several dead pooled connections in a row**
   - **Location:** `django/db/backends/postgresql/base.py:227-232`, `501-505`
   - **Category:** (c) implemented but wrong
   - **Spec:** S5, "Persistent connections": "database errors affect at most one request per each application's worker thread; if the connection becomes unusable, the next request gets a fresh connection."
   - **Scenario:** `"pool": True` with `CONN_HEALTH_CHECKS` at its default `False`, and the database restarts. The pool hands out each stale connection unchecked, so the next request gets another dead one. The comment "The pool only returns healthy connections" is only true when health checks are enabled.
   - **Why it matters:** without a pool and with `CONN_MAX_AGE=0`, a restart is invisible to later requests. With the default pool, as many requests as the pool has connections can fail.
   - **Verified:** a pool of 4 dead connections gave four consecutive `OperationalError`s and then recovered. There were no failures without a pool or with checks enabled.
   - **Fix:** enable the check by default for pools, or document that `CONN_HEALTH_CHECKS` should be on, and correct the comment.

7. **Session state leaks between requests, and the documented remedy is unavailable**
   - **Location:** `django/db/backends/postgresql/base.py:391-397` (no reset on return), `404-408` (setup skipped when pooled); `docs/ref/databases.txt:248-271`
   - **Category:** (a) partial
   - **Spec:** S5, "Persistent connections": "If you modify parameters such as the connection's isolation level or time zone, you should either restore Django's defaults …, or disable persistent connections." "Optimizing PostgreSQL's configuration": "Django needs the following parameters for its database connections".
   - **Scenario:** with `CONN_MAX_AGE=0` and the pool on, a view runs `SET TIME ZONE 'Asia/Tokyo'` or changes the isolation level. The connection returns to the pool unchanged, and an unrelated request on any thread inherits it.
   - **Why it matters:** the docs tie this caveat to persistent connections, which pooling rejects. Pool users get no warning, and the leak now crosses threads.
   - **Verified:** the next pooled checkout still had `Asia/Tokyo` and the altered isolation level. Without a pool it was back to the defaults.
   - **Fix:** at minimum, document it in the "Connection pool" section. Re-checking the time zone at checkout is cheap, since it reads a cached parameter status.

8. **Undocumented restriction: `pool` with a non-zero `CONN_MAX_AGE` raises**
   - **Location:** `django/db/backends/postgresql/base.py:209-212`; missing from `docs/ref/databases.txt:248-271` and `docs/ref/settings.txt:594-604`
   - **Category:** (b) for the restriction, (a) for the missing docs
   - **Spec:** S5, `CONN_MAX_AGE`: "Use 0 to close database connections at the end of each request … and None for unlimited persistent database connections." Neither this nor S2 mentions an incompatibility.
   - **Scenario:** a site with `CONN_MAX_AGE=60` or `None` adds `"pool": True`. The first database access raises `ImproperlyConfigured: Pooling doesn't support persistent connections.`
   - **Why it matters:** the restriction is sensible, but sites already using persistent connections are likely adopters and will only discover it at runtime.
   - **Verified:** reproduced for `60` and `None`.
   - **Fix:** document it in the pool section and under `CONN_MAX_AGE`.

9. **Minimum `psycopg-pool` version is not stated or checked (minor)**
   - **Location:** `django/db/backends/postgresql/base.py:228-234`; `docs/ref/databases.txt:270`; `tests/requirements/postgres.txt:3`
   - **Category:** (a) partial
   - **Spec:** S3: "This option requires psycopg[pool] or psycopg-pool to be installed".
   - **Scenario:** the code always passes `check=`, and the test requirements ask for `psycopg-pool>=3.2.0`, but the docs give no minimum. An older installed pool would satisfy the docs and could fail with a raw `TypeError`.
   - **Verified:** the mismatch between docs and test requirements is confirmed from source. That releases before 3.2 lack `check` is from general knowledge and was not verified offline.
   - **Fix:** document `psycopg-pool` 3.2+.

**No problem found by reading the source:** `client_encoding`, server-side binding, the configured isolation level at checkout, the missing-`psycopg_pool` error, the release note (S4), and non-pooled time zone and role setup.

## Summary

Standards: 12 findings (4 hard violations, 8 judgement calls), worst is the untested `assume_role` + pool path (Standards 1); Spec: 9 findings, worst is test setup running migrations and flushes against the real database through a stale pool (Spec 2).
