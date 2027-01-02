## Review: Refs #33497 -- Added connection pool support for PostgreSQL. (django/django#17914)

**Verdict: Request changes.** Three correctness defects were reproduced at the reviewed head, one of them a regression in shared code that affects every database backend. The feature itself is well scoped and the happy path works; the defects are in the corners around it.

**Reviewed ref:** `review-head` = `fad334e1a9b54ea1acb8cce02a25934c5acfe99f`, range `main...review-head` (merge base `bcccea3ef31c777b73cba41a6255cd866bf87237`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after every probe. The clone was not modified.

### Context

The change adds an opt-in `OPTIONS["pool"]` for the PostgreSQL backend (psycopg 3 only). A class-level `_connection_pools` dict holds one `psycopg_pool.ConnectionPool` per alias; `get_new_connection()` checks a connection out, `_close()` returns it, and time zone / role setup moves into a pool `configure` callback. To keep a wrapper from silently reconnecting after its pooled connection was returned mid-transaction, `BaseDatabaseWrapper.ensure_connection()` gains a guard that raises `ProgrammingError`.

Size: +325 / −44 over 8 files, one logical change with tests and docs. That is acceptable, though it folds a refactor (time zone / role setters moved to module functions) into the feature; see finding 4.

### Findings

Ordered by leverage. Unprefixed items are required before merge. Every item is labelled as a regression from this change or as pre-existing; **no purely pre-existing defects are reported**.

#### 1. `django/db/backends/base/base.py:274-277` — the new guard permanently disables a connection closed inside an atomic block when autocommit is off (regression, all backends)

`Atomic.__exit__` handles "outermost block exit when autocommit was disabled" by setting `connection.connection = None` and deliberately leaving `in_atomic_block = True` and `closed_in_transaction = True` (`django/db/transaction.py:308-311`). On `main` that was harmless: the next `ensure_connection()` called `connect()`, which resets both flags ("In case the previous connection was closed while in an atomic block"). With the new guard, `connection is None and in_atomic_block and closed_in_transaction` is exactly that leftover state, so `connect()` is never reached again.

Reproduced at head on SQLite (file database): `connection.set_autocommit(False)`; `with transaction.atomic(): connection.close()`; afterwards the state is `connection=None in_atomic_block=True closed_in_transaction=True`, and every later `connection.cursor()` raises `ProgrammingError: Cannot open a new connection in an atomic block.` `connection.close()` does not clear it (it returns early on `closed_in_transaction`), and `close_old_connections()` skips wrappers whose `connection` is `None`. Calling `connection.connect()` directly, which is what `ensure_connection()` did on `main`, recovers.

**Why it matters:** This is in shared code, so it hits SQLite, MySQL, Oracle and non-pooled PostgreSQL, not just pool users. Any project running with `AUTOCOMMIT: False` or `set_autocommit(False)` whose connection is closed mid-block (explicit `close()`, or a failed health check in `close_if_health_check_failed()`) is left with a thread-local wrapper that raises on every query until the process restarts. Previously it reconnected on the next query.

**Suggested fix:** Clear the stale flag where the block really ends: set `connection.in_atomic_block = False` next to `connection.connection = None` in the autocommit-disabled branch of `Atomic.__exit__`. Alternatively make the guard depend on still being inside a block (`self.atomic_blocks` is empty after the outermost exit). Add a backend-agnostic regression test under `tests/transactions` that closes inside `atomic()` with autocommit off and then queries.

#### 2. `django/db/backends/postgresql/base.py:98-104` — `"pool"` combined with `"assume_role"` can never obtain a connection (regression: new feature breaks an existing documented option)

`ensure_role()` builds its SQL with `ops.compose_sql()`, which is `mogrify(sql, params, self.connection)` (`operations.py:192-193`), and `mogrify` opens a cursor on the **Django wrapper** (`psycopg_any.py:20-22`), not on the raw connection being configured. Under a pool, `_configure_connection` (called at `base.py:380-381`) runs inside the pool's `configure` callback on a pool worker thread while the wrapper is still blocked in `pool.getconn()`. The wrapper has no connection yet, so `wrapper.cursor()` calls `ensure_connection()` → `connect()` → `pool.getconn()` again, from inside the pool's own worker. Every worker blocks waiting for a connection that only the workers can produce.

Reproduced at head against a local fake PostgreSQL listener with psycopg 3.3.6 / psycopg_pool 3.3.3:

- `OPTIONS={"assume_role": "app_owner"}`: server receives `SELECT set_config('TimeZone', …)`, `SET ROLE 'app_owner'`, then the query. Works.
- Same plus `"pool": {"min_size": 1, "max_size": 2, "timeout": 3}`: `OperationalError: couldn't get a connection after 3.00 sec`. `DatabaseWrapper.connect()` was entered from `MainThread`, `pool-1-worker-0` and `pool-1-worker-2`, and `SET ROLE` never reached the server.

**Why it matters:** With the default pool timeout every request hangs for 30 seconds and then fails, so the two options are mutually exclusive without any error saying so. It also runs a thread-bound `DatabaseWrapper` from foreign threads, which the comment at `base.py:370-373` ("does not access anything on self aside from variables") says must not happen. The test for `assume_role` (`test_connect_role`, `tests/backends/postgresql/tests.py:395`) was switched to `no_pool_connection()`, so a pool-enabled CI run cannot catch this.

**Suggested fix:** Compose the statement against the raw connection passed to `ensure_role()` instead of through `ops.connection`, for example `ClientCursor(connection).mogrify("SET ROLE %s", [role_name])` on psycopg 3. Add a test that connects through a pool with `assume_role` set.

#### 3. `django/db/backends/postgresql/base.py:208-241` — the pool is keyed only by alias, so it survives `settings_dict["NAME"]` changes and keeps serving the old database (regression)

The pool freezes its connection kwargs (including `dbname`) when first built and is looked up by `self.alias` alone. Django's test machinery repoints an alias by editing `settings_dict` and closing the connection: `create_test_db()` (`base/creation.py:64-66`), `setup_worker_connection()` (`base/creation.py:383-384`) and `set_as_test_mirror()` (`base/creation.py:111`). The PR adds `close_pool()` to `_clone_test_db` and `_destroy_test_db` but not to these, so a pool that already exists keeps handing out connections to the previous database.

Reproduced at head against the fake listener by replaying what `create_test_db()` does: one query, `connection.close()`, `settings_dict["NAME"] = "test_prod"`, another query. Without a pool the second session's startup database is `test_prod`. With `"pool"` set it is still `prod`, and `_connection_pools["default"].kwargs["dbname"]` is `prod`.

**Why it matters:** The precondition is any query on the alias before the test database is set up (an `AppConfig.ready()` or import-time query; Django warns about these but tolerates them). Before this change that was safe because `close()` plus the rename was enough. With a pool, the whole test run, including `migrate` and `TransactionTestCase` flushes, then executes against the non-test database. I did not reproduce the parallel-runner variant; the `setup_worker_connection()` claim is from reading the code.

**Suggested fix:** Tie the pool's identity to what it connects to rather than to the alias alone: store the params the pool was built from and rebuild (closing the old pool) when `get_connection_params()` no longer matches, or at minimum call `close_pool()` wherever the PostgreSQL creation class repoints `NAME`. The first option would also remove the test-only workarounds in finding 8.

#### 4. `django/db/backends/postgresql/base.py:89-104` — `DatabaseWrapper.ensure_role()` is removed and connection setup no longer goes through overridable methods (regression)

On `main`, `init_connection_state()` called `self.ensure_timezone()` and `self.ensure_role()`. At head it calls `_configure_connection()`, which calls the new module-level `ensure_timezone()` / `ensure_role()` functions directly (`base.py:376`, `base.py:381`); `DatabaseWrapper.ensure_role()` no longer exists and `DatabaseWrapper.ensure_timezone()` is now reached only from `django/test/signals.py`.

**Why it matters:** `ensure_timezone()` is a `BaseDatabaseWrapper` hook (`base/base.py:127`), and PostgreSQL-derived backends subclass this wrapper. A subclass override of either method is now silently ignored on connect, and a caller of `ensure_role()` gets `AttributeError`, with no release note. The module functions also share names with the method, which makes `ensure_timezone(...)` inside the class easy to misread.

**Suggested fix:** Keep them as methods that take the raw connection (for example `_configure_timezone(self, connection)` and `_configure_role(self, connection)`), have `_configure_connection()` dispatch through `self`, and keep `ensure_role()` as a thin wrapper or document its removal. This is the same code finding 2 has to touch.

#### 5. `docs/ref/databases.txt:270-271` — the docs say `"pool"` "is ignored with `psycopg2`", but the code raises (regression, docs)

`get_connection_params()` raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")` (`base.py:290-292`), and the new test asserts that error while being named `test_connect_pool_setting_ignored_for_psycopg2` (`tests/backends/postgresql/tests.py:349`).

**Why it matters:** A psycopg2 user following the docs expects a no-op and gets a startup failure on first connection.

**Suggested fix:** Change the sentence to say the option requires psycopg 3 and raises `ImproperlyConfigured` with `psycopg2`, and rename the test to match.

#### 6. **Consider:** `tests/backends/postgresql/tests.py:329-337` — the tests would not catch the regressions above

- `test_cannot_open_new_connection_in_atomic_block` sets `in_atomic_block` and `closed_in_transaction` by hand, so it asserts the guard's condition rather than behaviour reached through `atomic()`. The guard lives in the base wrapper but its only test is PostgreSQL- and psycopg3-only; there is no test for recovery after the block ends (finding 1).
- Nearly every existing connection test was switched from `connection.copy()` to `no_pool_connection()`, so with a pool enabled in CI the combinations `pool` + `assume_role`, `isolation_level`, `server_side_binding` and `cursor_factory` are never exercised (finding 2).
- `test_pooling_health_checks` (`:312-326`) asserts the private `pool._check` attribute rather than observable behaviour.

**Why it matters:** The suite passes at head while findings 1 and 2 are live, so it gives no protection for these paths.

**Suggested fix:** Add the two regression tests named in findings 1 and 2, and one pooled variant of the option tests.

#### 7. **Optional:** `django/db/backends/postgresql/base.py:228-234` — reserved keys in the `"pool"` dict fail with a bare `TypeError`

The docs say the dict is "passed to `ConnectionPool`", but `kwargs`, `open`, `configure` and `check` are also passed explicitly. Reproduced: `"pool": {"check": None}` raises `TypeError: psycopg_pool.pool.ConnectionPool() got multiple values for keyword argument 'check'` on first connection.

**Why it matters:** A user setting a documented `ConnectionPool` argument gets an error that does not mention Django's settings.

**Suggested fix:** Reject those keys with `ImproperlyConfigured`, or document them as reserved.

#### 8. **Optional:** `django/db/backends/postgresql/base.py:243-246` — test-only pool invalidation is bolted onto production paths

`ensure_timezone()` now closes the alias's shared pool for every thread (`:362-364`), and `_close()` reaches into psycopg's private `connection._pool` (`:395`); both are commented as workarounds for tests changing settings. `close_pool()` evaluates the `pool` property up to three times, and because the property builds lazily, closing when no pool exists constructs one only to discard it (reproduced: `ensure_timezone()` with no pool constructs one `ConnectionPool`) and raises `ImproperlyConfigured` if `CONN_MAX_AGE` is non-zero. The unguarded `del self._connection_pools[self.alias]` can raise `KeyError` if two threads close concurrently.

**Why it matters:** A method named `ensure_timezone` tearing down a process-wide pool is surprising, and the private-attribute dependency can break on a psycopg_pool upgrade.

**Suggested fix:** Have `close_pool()` do `pool = self._connection_pools.pop(self.alias, None)` and close that, without going through the property. The params-based pool identity from finding 3 would make the `ensure_timezone()` and `_pool` workarounds unnecessary.

#### 9. **Optional:** `docs/ref/databases.txt:250-271` — the new section omits constraints the code enforces

- `CONN_MAX_AGE` must be `0`; otherwise `ImproperlyConfigured("Pooling doesn't support persistent connections.")` is raised lazily on first use (`base.py:209-212`).
- `"pool": True` uses psycopg_pool's defaults: `min_size=4`, `max_size` equal to `min_size`, `timeout=30`. A process therefore gets at most four concurrent connections, and a fifth thread waits 30 seconds and then gets `OperationalError`.
- The backend passes `check=ConnectionPool.check_connection` (`base.py:232`). The PR pins `psycopg-pool>=3.2.0` in `tests/requirements/postgres.txt`, but the docs give no minimum version. I could not install an older release offline to confirm how it fails.

**Why it matters:** The example in the docs is `"pool": True`, which is the configuration most likely to hit the four-connection ceiling on threaded or ASGI deployments.

**Suggested fix:** Add the `CONN_MAX_AGE` requirement, the minimum psycopg-pool version, and a sentence on sizing to the section.

#### 10. **Nit:** `django/db/backends/postgresql/base.py:236` — comment typo, and a redundant deep copy in the test helper

"during it's init" should be "its init". In `no_pool_connection()` (`tests/backends/postgresql/tests.py:26`) the `copy.deepcopy(connection.settings_dict)` repeats what `connection.copy()` already does (`base/base.py:789`).

**Why it matters:** Cosmetic only.

**Suggested fix:** Fix the typo and drop the extra `deepcopy`.

### Axis summary

- **Correctness:** Findings 1–3 and 5. The pooled happy path (checkout, return, time zone configuration, `PoolTimeout` surfacing as `OperationalError`) behaved correctly in the probes.
- **Readability:** Mostly clear. The `pool` property does validation, import, construction and registration in one getter; findings 8 and 10 cover the rest.
- **Architecture:** Finding 4 (override points removed), finding 3 (pool identity), finding 8 (test concerns in production methods). The base-class guard is generic in form but exists for one backend's feature, and it is where finding 1 comes from.
- **Security:** Nothing found. The role name is still bound as a parameter, no secrets are logged, and `psycopg-pool` is an optional dependency from the psycopg maintainers, imported lazily.
- **Performance:** Nothing material. `self.pool` is evaluated on every cursor creation (one dict lookup for non-pool users), `pool.open()` takes the pool lock on every checkout, and `get_connection_params()` is still computed per connect although unused on the pooled path.

### Dead code

None that needs removal. `conn_params` is unused in the pooled branch of `get_new_connection()` and the `self.connection is not None` check in `init_connection_state()` is always true when reached from `connect()`; both are harmless.

### Verification

- **Ran at head:** `tests/runtests.py backends transactions --settings=test_sqlite` → 397 tests, OK, 114 skipped. All PostgreSQL tests, including every test added by this PR, are among the skipped ones.
- **Not run:** Any test against a live PostgreSQL server; none is provisioned. The new tests in `tests/backends/postgresql/tests.py` were reviewed by reading only.
- **Probes:** Scratch scripts in the private work directory, run with `PYTHONPATH=<clone>` and bytecode writing disabled: a SQLite script for finding 1, and a minimal fake PostgreSQL wire-protocol listener on localhost for findings 2, 3, 7 and 8. The fake listener only records startup parameters and queries, so these probes show what Django sends, not real server behaviour.
- **Condition-inversion experiment:** Not performed. The skill asks for a mutation run, but the task does not explicitly permit testing a disposable copy and the clone must not be changed. It would also have been uninformative here: the only test covering a condition this PR adds outside PostgreSQL-only code is itself PostgreSQL-only and skipped. From reading, inverting the guard in `ensure_connection()` would not be caught by any test that runs on SQLite.
- **Author's verification story:** The packet contains no CI results or manual test notes, so I cannot confirm what the author ran.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements
- [ ] Edge cases handled — findings 1, 2, 3
- [ ] Error paths handled — findings 1, 7
- [ ] Tests cover the change adequately — finding 6

#### Readability
- [x] Names are clear and consistent — except the module functions shadowing method names (finding 4)
- [x] Logic is straightforward
- [x] No unnecessary complexity

#### Architecture
- [ ] Follows existing patterns — finding 4
- [x] No unnecessary coupling or dependencies
- [ ] Appropriate abstraction level — findings 3, 8
- [x] Refactors reduce complexity rather than relocate it
- [ ] No feature logic in shared modules; file stays within a healthy size — the base-wrapper guard (finding 1); file sizes are fine (615 and 792 lines)

#### Security
- [x] No secrets in code
- [x] Input validated at boundaries
- [x] No injection vulnerabilities
- [x] Auth checks in place (not applicable)
- [x] External data sources treated as untrusted (not applicable)

#### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

#### Verification
- [x] Tests pass — SQLite subset only; PostgreSQL tests could not be run
- [x] Build succeeds (not applicable, pure Python)
- [x] Manual verification done — probes described above

#### Verdict
- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

**Merge recommendation:** Do not merge yet. Findings 1–5 should be addressed first; 1 and 2 are small, local fixes, and 3 is the one that needs a design decision (pool identity by connection params versus explicit invalidation). Findings 6–10 are at the author's discretion, though the regression tests in 6 should accompany the fixes for 1 and 2.
