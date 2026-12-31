## Standards

### Documented standards

- **Optional dependency** `tests/backends/postgresql/tests.py:236–346` — The psycopg 3 guard lets tests run without `psycopg_pool`. The import at line 238 fails and other tests access the missing package through `new_connection.pool`. `docs/internals/contributing/writing-code/unit-tests.txt:44–45` says tests requiring missing optional dependencies are skipped. Guard the tests that use the package on its availability.

- **Exception assertion** `tests/backends/postgresql/tests.py:261` — `with self.assertRaises(PoolTimeout):` leaves the message unchecked. `docs/internals/contributing/writing-code/coding-style.txt:103–110` calls for checking exception messages. Use `assertRaisesMessage()` with a stable part of the timeout message.

- **Comment wording** `django/db/backends/postgresql/base.py:225` — “Ensure we run” here, “Since we do not open” at line 236, and “we cannot easily change” in `tests/backends/postgresql/tests.py:28` conflict with the guidance to avoid “we” in comments in `docs/internals/contributing/writing-code/coding-style.txt:93`. Use imperative wording such as “Enable autocommit” and describe what the pool does directly.

- **Convenience import** `django/db/backends/base/base.py:20` — `from django.db.utils import DatabaseErrorWrapper, ProgrammingError` bypasses the public export of `ProgrammingError` in `django/db/__init__.py:15`. `docs/internals/contributing/writing-code/coding-style.txt:206–213` calls for convenience imports when available. Import `ProgrammingError` from `django.db`.

- **Feature documentation** `docs/ref/databases.txt:271` — The phrase “is ignored with ``psycopg2``” contradicts the `ImproperlyConfigured` exception at `django/db/backends/postgresql/base.py:291–292`. The new-feature checklist in `docs/internals/contributing/writing-code/submitting-patches.txt:304–310` calls for documenting feature behavior. Document the error raised when pooling is enabled with psycopg2.

### Judgment calls

- **Possible Duplicated Code** `tests/backends/postgresql/tests.py:25–26` — `new_connection = connection.copy(alias)` already deep-copies the settings at `django/db/backends/base/base.py:789`. The next line repeats that work with `copy.deepcopy(connection.settings_dict)`. Remove the second copy.

- **Possible Duplicated Code** `tests/backends/postgresql/tests.py:279–343` — Several tests repeat `new_connection = no_pool_connection(alias="default_pool")`, set `new_connection.settings_dict["OPTIONS"]["pool"] = True`, and call `new_connection.close_pool()` in cleanup. Let the helper accept pool options and register cleanup once with `addCleanup()`.

- **Possible Mysterious Name** `tests/backends/postgresql/tests.py:349` — `test_connect_pool_setting_ignored_for_psycopg2` asserts that connecting raises `ImproperlyConfigured`. Rename it to `test_connect_pool_rejected_for_psycopg2`.

- **Possible Message Chains** `django/db/backends/postgresql/base.py:395` — `self.connection._pool.putconn(self.connection)` depends on a private driver field while the guard checks the wrapper’s current pool. The two pools can differ after a settings change. Save the originating pool at checkout and use that reference to return the connection.

## Spec

The PR title supplies the requirement. The packet includes no ticket text. I traced the code offline. Live PostgreSQL tests were unavailable.

- **High — Test setup can reuse the production database pool** `django/db/backends/postgresql/base.py:208` — “Refs #33497 -- Added connection pool support for PostgreSQL.” The alias cache retains the original connection parameters. If a query opens the pool before test setup, `django/db/backends/base/creation.py:64–66` returns the connection and changes `NAME`. Migrations and tests can then run against the original database. Close and evict the pool before switching databases and when restoring the original name with `keepdb=True`.

- **High — `assume_role` can prevent pool startup** `django/db/backends/postgresql/base.py:101` — “Refs #33497 -- Added connection pool support for PostgreSQL.” `ops.compose_sql()` opens a cursor on the Django wrapper through `operations.py:193` and `psycopg_any.py:21`. The wrapper is still waiting for checkout, so the configuration worker can block on the same pool or fail Django’s thread validation. Compose `SET ROLE` using the physical connection supplied to the callback.

- **Medium — Pool options behave differently from the documentation** `docs/ref/databases.txt:257` — “Refs #33497 -- Added connection pool support for PostgreSQL.” The documented dictionary form silently disables pooling for `pool={}` because `django/db/backends/postgresql/base.py:205` tests truthiness. Line 271 also promises psycopg2 will ignore the option, but a truthy value raises `ImproperlyConfigured` at `django/db/backends/postgresql/base.py:291–292`. Treat an empty dictionary as default pool options and document the psycopg2 error.

**Summary** — Standards: 9 findings, worst is the missing optional dependency guard. Spec: 3 findings, worst is test setup reusing the production database pool.
