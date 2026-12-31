# Code review: `main...review-head` (`fad334e1a9`, "Refs #33497 -- Added connection pool support for PostgreSQL.")

The ticket text wasn't available, so the only spec is the PR title. Spec findings rest on what that one line implies. No PostgreSQL server was available. The Spec reviewer reproduced behaviour offline with `psycopg_pool` 3.3.3 and a fake connection class; the Standards reviewer ran no tests or linters. I checked the code paths behind Spec findings 1 and 2 by reading them, but did not re-run the reproductions.

## Standards

### Hard violations

#### S1. "We" in code comments
`coding-style.txt`: "Avoid use of "we" in comments, e.g. "Loop over" rather than "We loop over"."
- `django/db/backends/postgresql/base.py:225`: `# Ensure we run in autocommit, Django properly sets it later on.` Suggested: `# Ensure autocommit is used; Django sets it properly later on.`
- `django/db/backends/postgresql/base.py:236`: `# parallel. Since we do not open the pool during it's init above,` Suggested: `# parallel. Since the pool isn't opened during its init above,` (also fixes `it's`).
- `tests/backends/postgresql/tests.py:27-28`: `# Ensure that the second connection circumvents the pool, this is kind` / `# of a hack, but we cannot easily change the pool connections.` Suggested: `# Circumvent the pool; the pooled connections can't be changed.`

#### S2. The documentation contradicts the code
`docs/ref/databases.txt:270-271` says the option "requires ``psycopg[pool]`` or :pypi:`psycopg-pool` to be installed and is ignored with ``psycopg2``."

It is not ignored. `get_connection_params()` raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")` (`base.py:290-292`), and the new test at `tests.py:353` asserts that error. `submitting-patches.txt` ("Patch style") requires a new feature to come with documentation, and this sentence gets the feature wrong.

Fix: say that it requires `psycopg` 3 and that `psycopg2` raises `ImproperlyConfigured`. Also rename `test_connect_pool_setting_ignored_for_psycopg2` (`tests.py:349`), for example to `test_pool_requires_psycopg3`.

### Judgement calls

#### S3. Possible Mysterious Name / hidden side effect: `close_pool()` can create a pool
`django/db/backends/postgresql/base.py:243-246`
```python
def close_pool(self):
    if self.pool:
        self.pool.close()
        del self._connection_pools[self.alias]
```
`self.pool` builds a pool if none exists, so "close" can construct one only to destroy it, including from `ensure_timezone()` on a settings change. It can also raise `ImproperlyConfigured` (`CONN_MAX_AGE`, missing `psycopg_pool`, or `psycopg2`).

Fix: `if pool := self._connection_pools.pop(self.alias, None): pool.close()`

#### S4. Possible Message Chain: reaching into private state
`django/db/backends/postgresql/base.py:395` (`self.connection._pool.putconn(self.connection)`) and `test_pooling_health_checks` (`self.assertIsNotNone(new_connection.pool._check)`).

Both depend on private attributes of `psycopg_pool`, which a dependency upgrade could break. The comment explains why the production line does it. Keeping your own reference to the source pool when calling `getconn()` would avoid `_pool`.

#### S5. Possible Mysterious Name: `no_pool_connection`
`tests/backends/postgresql/tests.py:24`. Most new tests call `no_pool_connection(alias="default_pool")` and then set `["OPTIONS"]["pool"] = True`, so the name says the opposite of what they do. The two-line setup also repeats (possible Duplicated Code). A helper such as `copy_connection(alias=None, pool=False)` would cover both.

#### S6. Possible Mysterious Name: local `connections` shadows the import
`tests/backends/postgresql/tests.py:248`: `connections = []` hides `django.db.connections`, imported at line 13. Rename it to `opened` or `pooled_wrappers`.

#### S7. Possible Mysterious Name: two `ensure_timezone`s
`django/db/backends/postgresql/base.py:89` and `:362`. The module function and the method share a name but differ: the method also closes the pool. More specific private helper names, such as `_set_connection_timezone` and `_set_connection_role`, would make the difference clear.

#### S8. Possible Repeated Switches
`django/db/backends/postgresql/base.py:345, 391, 404, 502`: `if self.pool:` branches the connection lifecycle in four places. A class per strategy is probably more than this needs, so this is low priority.

#### S9. Release note omits backend-level changes
`docs/releases/5.1.txt:165`. `submitting-patches.txt` (checklist) asks for a note if a change is backwards incompatible "in any way". The note covers only the new option, not:
- the removal of `DatabaseWrapper.ensure_role()`, which third-party subclasses could call or override;
- the new `ProgrammingError` in `BaseDatabaseWrapper.ensure_connection()`, which applies to every backend.

Both are internal and undocumented, so a mergeable patch could reasonably omit them.

#### S10. Gaps in the feature documentation
`docs/ref/databases.txt:250-271` does not say that pooling rejects persistent connections (`CONN_MAX_AGE` must be 0). It also omits the minimum `psycopg-pool` version, while `tests/requirements/postgres.txt` pins `>=3.2.0`.

## Spec

The basic pool is there: the `"pool"` option, checkout and return, the `CONN_MAX_AGE` guard and the `psycopg2` rejection. It does not yet work correctly with `assume_role`, test database handling or forked processes. Every finding is measured against "Added connection pool support for PostgreSQL."

### (a) Missing or partial

Nothing is wholly absent. Support is partial for `assume_role` (P1), test database handling (P2, P3, P5) and process lifecycle (P4).

### (c) Implemented, but wrong

#### P1. Critical: `assume_role` with a pool means no connection can ever be made
`django/db/backends/postgresql/base.py:381` (callback registered at `:231`)
- Cause: the pool runs `_configure_connection` in its worker thread. `ensure_role` calls `ops.compose_sql`, which calls `mogrify(..., self.connection)` (`operations.py:193`). That opens `.cursor()` on the Django wrapper, not on the new psycopg connection, so the wrapper calls `connect()` and then `pool.getconn()` from inside the pool's own configure step.
- Scenario: `OPTIONS={"pool": True, "assume_role": "app_role"}`, then any query.
- Result: every new connection fails to configure, and the caller gets `OperationalError: couldn't get a connection after N sec`. Reproduced.
- Why it matters: an existing, documented option is unusable with pooling. The worker thread also mutates a wrapper owned by another thread, which the method's own comment says not to do.
- Fix: compose against the raw connection, for example `psycopg.sql.SQL("SET ROLE {}").format(sql.Literal(role))`. Add a test for pool plus `assume_role`.

#### P2. Critical: the cached pool keeps the old database name
`django/db/backends/postgresql/base.py:208`
- Cause: pools are cached by alias only, and connection parameters are frozen when the pool is created. `create_test_db`, `set_as_test_mirror`, `setup_worker_connection` and `destroy_test_db(keepdb=True)` all change `NAME` without closing the pool.
- Scenario: something queries `default` before test database creation (for example in `AppConfig.ready()`). `create_test_db` then sets `NAME="test_prod"` and calls only `close()`, which returns the connection to the pool.
- Result: `migrate`, and then the tests including flushes, run against **`prod`**. With `keepdb=True` the reverse happens: after `NAME` is restored, connections still go to `test_prod`. Both directions reproduced.
- Why it matters: possible data loss in the real database.
- Fix: key the cache on the connection parameters as well, or close the pool wherever `NAME` changes.

#### P3. High: the `postgres` database fallback leaves a pool pointing at another database
`django/db/backends/postgresql/base.py:209` (triggered by `:534`, `alias=self.alias`)
- Scenario: the `postgres` database is unreachable, so `_nodb_cursor` falls back to a wrapper with the real alias and the `NAME` of the first PostgreSQL connection that isn't `postgres`. It creates and caches a pool under that alias, and `conn.close()` does not remove it.
- Result: every later connection for the alias goes to the fallback database. Reproduced: alias `default` with `NAME="prod"` connected to `some_other_db`.
- Why it matters: this path runs during test database creation, so it compounds P2.
- Fix: strip `"pool"` from the fallback wrapper's `OPTIONS`.

#### P4. High: forked processes inherit an open pool
`django/db/backends/postgresql/base.py:200`
- Scenario: a pool exists in the parent at `fork()`, for example with a prefork server that preloads the app, or with the parallel test runner if anything queries after cloning.
- Result: the child has a pool marked open with no worker threads, and idle connections whose sockets it shares with the parent. `setup_worker_connection` updates `NAME` and calls only `close()`, so the worker keeps using the old database. Reproduced: the child set `NAME="test_prod_1"` and still got a `prod` connection.
- Why it matters: `connections.close_all()`, the usual step before forking, now only returns connections to the pool, and there is no public way to close pools.
- Fix: discard inherited pools when the PID changes, and call `close_pool()` in `setup_worker_connection`.

#### P5. Medium: test teardown and cloning close only one alias's pool
`django/db/backends/postgresql/creation.py:90` (and `:61`)
- Scenario: a `TEST["MIRROR"]` alias, or a second alias on the same database, has used its pool.
- Result: its idle connections (`min_size` is 4 by default) stay open, so `DROP DATABASE` or `CREATE DATABASE ... TEMPLATE` would fail with "being accessed by other users". The mirror pool staying open after `destroy_test_db` was reproduced; the server error is inferred.
- Fix: close every pool connected to the target database.

#### P6. Medium: `"pool": {}` silently turns pooling off
`django/db/backends/postgresql/base.py:205`

The new docs say to set `"pool"` to "a dict to be passed to `ConnectionPool`, or to `True`". An empty dict is falsy, so `pool` returns `None` and no pooling happens, with no error. Reproduced. Fix: disable pooling only when `pool_options` is `False` or `None`.

#### P7. Medium: connection setup errors are reported as pool timeouts
`django/db/backends/postgresql/base.py:345`
- Scenario: a wrong password, missing database or bad time zone name, with pooling on.
- Result: the pool logs the real error from a background thread and retries. The request blocks for 30 s by default and then raises a bare "couldn't get a connection".
- Why it matters: misconfiguration is much harder to diagnose than without a pool.
- Fix: chain or surface the underlying error, or document the `psycopg.pool` logger.

#### P8. Low: the docs say `psycopg2` ignores the option, but the code raises
`docs/ref/databases.txt:271` and `django/db/backends/postgresql/base.py:292`

The docs say the option "is ignored with `psycopg2`". The code raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")`, and the added test expects that despite being named `..._setting_ignored_for_psycopg2`. Fix: correct the docs.

#### P9. Low: no minimum `psycopg-pool` version check or documentation
`django/db/backends/postgresql/base.py:232`

`check=` is always passed and, as far as the reviewer knows, only exists from `psycopg-pool` 3.2 (not verified against an older install). A 3.1 install would then fail with a raw `TypeError`. Only `tests/requirements` states `>=3.2.0`.

Separately, putting `open`, `configure`, `check` or `kwargs` in the pool dict raises "got multiple values for keyword argument" (reproduced with `open`). The docs don't say these are reserved.

#### P10. Low: `close_pool()` builds a pool in order to close it
`django/db/backends/postgresql/base.py:244`
- `if self.pool:` creates a pool when none exists. With `CONN_MAX_AGE != 0`, `close_pool()` therefore raises `ImproperlyConfigured` (reproduced). This also affects `ensure_timezone` on a settings change.
- Two threads closing at once can hit `KeyError` on the `del` (from reading the code, not reproduced).
- Fix: `pool = self._connection_pools.pop(self.alias, None)`, then close it if present.

### (b) Behaviour not asked for

Neither of these is clearly unjustified.

#### P11. Low: a new guard applies to every backend
`django/db/backends/base/base.py:274` raises `ProgrammingError("Cannot open a new connection in an atomic block.")`. The pool needs it, because pooled `_close` sets `connection = None`. Other backends keep the connection object there in normal use, so they are not expected to hit it.

#### P12. Low: subclass hooks are no longer called
`django/db/backends/postgresql/base.py:401`. `DatabaseWrapper.ensure_role()` is removed, and `init_connection_state` no longer calls `self.ensure_timezone()`. A third-party backend that overrides either one would have its override silently skipped, even with pooling off. Keeping the methods as wrappers would avoid this.

---

**Summary:** Standards has 10 findings (2 hard violations, 8 judgement calls); the worst is S2, documentation saying `psycopg2` ignores `"pool"` when it raises. Spec has 12 findings; the worst is P2, where a pool created before test setup keeps pointing at the real database, so tests and flushes can run against it.
