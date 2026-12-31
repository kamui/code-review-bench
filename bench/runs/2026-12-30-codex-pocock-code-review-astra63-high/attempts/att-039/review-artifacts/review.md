## Standards

### Documented standards

- **Pooled role setup lacks coverage** — `django/db/backends/postgresql/base.py:101,380–381`. `docs/internals/contributing/writing-code/submitting-patches.txt:305` calls for tests that exercise all new code. `tests/backends/postgresql/tests.py:402` bypasses the pool, so it misses `ops.compose_sql()` opening a Django cursor while the wrapper is waiting for its first connection. That nested checkout can time out. Compose `SET ROLE` on the supplied connection and add a pooled `assume_role` test.

- **Missing optional dependency guard** — `tests/backends/postgresql/tests.py:236,277,286,311`. `docs/internals/contributing/writing-code/unit-tests.txt:42–45,350–361` says tests with missing optional dependencies are skipped. These four tests check only for psycopg 3. Masking `psycopg_pool` reproduced one `ModuleNotFoundError` and two `ImproperlyConfigured` failures. Guard the four tests that require the package and test the missing-package error separately.

- **Incomplete configuration guidance** — `docs/ref/databases.txt:255–258,270–271`. `docs/internals/contributing/writing-documentation.txt:75–81` calls for reference guides to describe how the feature works. The text says psycopg2 ignores pooling, but `django/db/backends/postgresql/base.py:290–292` rejects it. Lines 209–212 also reject persistent connections. Document the exception and the requirement to set `CONN_MAX_AGE` to `0`.

- **Unchecked timeout message** — `tests/backends/postgresql/tests.py:261`. `docs/internals/contributing/writing-code/coding-style.txt:103–110` calls for `assertRaisesMessage()`. The current `assertRaises(PoolTimeout)` checks only the exception type. Assert a stable part of the checkout timeout message with `assertRaisesMessage()`.

- **Convenience import** — `django/db/backends/base/base.py:20`. `docs/internals/contributing/writing-code/coding-style.txt:206` asks contributors to use convenience imports. `django.db` already exports `ProgrammingError`. Import it alongside `DatabaseError` and `NotSupportedError` on line 14.

- **Comment wording** — `django/db/backends/postgresql/base.py:225,236`. `docs/internals/contributing/writing-code/coding-style.txt:93` asks contributors to avoid “we” in comments. Both comments here and `tests/backends/postgresql/tests.py:28` use it. Describe when Django sets autocommit, when the pool opens, and why the test bypasses the pool.

### Judgment calls

- **Possible Message Chains** — `django/db/backends/postgresql/base.py:395`. `self.connection._pool.putconn(self.connection)` relies on a private driver attribute to find the pool that issued the connection. Save the pool at checkout and return the connection through that reference.

- **Possible Duplicated Code** — `tests/backends/postgresql/tests.py:25–26`. `connection.copy(alias)` already deep-copies settings in `django/db/backends/base/base.py:789`, so `new_connection.settings_dict = copy.deepcopy(connection.settings_dict)` repeats that work. Remove the second copy.

- **Possible Duplicated Code** — `tests/backends/postgresql/tests.py:279–280,313–314,330–331,341–342`. Four tests repeat `no_pool_connection(alias="default_pool")` followed by `new_connection.settings_dict["OPTIONS"]["pool"] = True`. Each disables pooling only to enable it again. Extract a helper that creates a copy with pooling enabled.

- **Possible Mysterious Name** — `tests/backends/postgresql/tests.py:349`. `test_connect_pool_setting_ignored_for_psycopg2` asserts that the setting raises `ImproperlyConfigured`. The name suggests the connection succeeds. Rename it to `test_connect_pool_setting_rejected_for_psycopg2`.

## Spec

The packet supplies the PR intent for all four findings, “Refs #33497 -- Added connection pool support for PostgreSQL.” It includes no ticket text. Checks used mocks and local dependencies because no PostgreSQL server was available.

- **Critical — Test writes can reach the original database** — `django/db/backends/postgresql/base.py:208,239–241`. The pool cache uses only the alias. If a pool exists before `create_test_db()` switches `NAME`, closing the wrapper leaves that pool available. A mocked run confirmed that `migrate` saw the test database name while the pool still targeted the original database. Invalidate the pool when switching or restoring database targets and use `NO_DB_ALIAS` for the `_nodb_cursor()` fallback.

- **High — `assume_role` can stall the first checkout** — `django/db/backends/postgresql/base.py:101,381`. The pool worker calls `ops.compose_sql()`, which calls `mogrify()` with the Django wrapper. Opening that wrapper’s cursor requests another connection from the same pool before the first is ready. The checkout can time out. Render `SET ROLE` using the physical connection passed to the configuration callback.

- **Medium — Pool dictionaries behave inconsistently** — `django/db/backends/postgresql/base.py:205,228–233`. `docs/ref/databases.txt:255–258` says a dictionary is passed to `ConnectionPool`. The truthiness check silently disables pooling for `{}`. Supplying `check`, `configure`, `open`, or `kwargs` duplicates a keyword Django already passes and raises `TypeError`. Treat `{}` as default pool options and explicitly validate or document the keys Django reserves.

- **Low — The psycopg2 fallback is misleading** — `docs/ref/databases.txt:270–271`. The guide says psycopg2 ignores `pool`. `django/db/backends/postgresql/base.py:290–292` and `tests/backends/postgresql/tests.py:348–354` explicitly reject it, so enabling pooling can prevent connections. State that pooling requires psycopg 3 and `CONN_MAX_AGE=0`.

No clear scope creep was found.

**Summary** — Of 10 Standards findings, the most serious is missing coverage for pooled role setup. Of 4 Spec findings, the most serious is the risk of test writes reaching the original database.
