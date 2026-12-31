## Standards

### Documented standards

- **Four tests require an optional dependency** (`tests/backends/postgresql/tests.py:238`). With psycopg 3 alone, importing `PoolTimeout` fails and the tests at lines 279, 289, and 313 raise `ImproperlyConfigured`. The unit test guide says tests with missing optional dependencies skip. Guard these four tests with a `psycopg_pool` availability check. See `docs/internals/contributing/writing-code/unit-tests.txt:360`.

- **The timeout assertion skips the message check** (`tests/backends/postgresql/tests.py:261`). `with self.assertRaises(PoolTimeout)` accepts any timeout message. Django’s coding style calls for checking the exception message. Use `assertRaisesMessage()` with the stable part of the timeout message. See `docs/internals/contributing/writing-code/coding-style.txt:103`.

- **Three comments use “we”** (`django/db/backends/postgresql/base.py:225`). “Ensure we run” and “Since we do not open” at lines 225 and 236 and “we cannot easily change” in `tests/backends/postgresql/tests.py:28` conflict with Django’s guidance to avoid “we” in comments. Describe the pool’s behavior directly. See `docs/internals/contributing/writing-code/coding-style.txt:93`.

### Judgment calls

- **Possible Mysterious Name** (`tests/backends/postgresql/tests.py:349`). `test_connect_pool_setting_ignored_for_psycopg2` expects `ImproperlyConfigured`. The name describes the opposite behavior. Rename it to `test_psycopg2_rejects_pooling` and correct the “is ignored” claim in `docs/ref/databases.txt:271`.

- **Possible Duplicated Code** (`tests/backends/postgresql/tests.py:26`). `new_connection.settings_dict = copy.deepcopy(connection.settings_dict)` repeats `BaseDatabaseWrapper.copy()` at `django/db/backends/base/base.py:789`. Tests at lines 279, 289, 313, and 330 also repeat `no_pool_connection(alias="default_pool")` followed by setting `pool` to `True`. Remove the second deep copy and let the helper accept a pool setting.

- **Possible Message Chains** (`django/db/backends/postgresql/base.py:395`). `self.connection._pool.putconn(self.connection)` relies on psycopg’s private ownership field to return a connection after pool replacement. Track the originating pool at checkout and use that reference on return.

## Spec

The packet gives one explicit requirement, “Added connection pool support for PostgreSQL.” The issue body was unavailable. I found no clear scope creep. I reviewed the code statically because no PostgreSQL server was provisioned.

- **High — Test migrations can run against the original database** (`django/db/backends/postgresql/base.py:208`). If a startup query opens the pool, `create_test_db()` returns the connection to it and changes `NAME` before running `migrate` (`django/db/backends/base/creation.py:63-78`). The alias still selects the original pool, so migrations and tests can write to the original database. Close and evict the alias’s pool before switching to the test database.

- **High — `assume_role` can block the first checkout** (`django/db/backends/postgresql/base.py:101`). `ops.compose_sql()` calls `mogrify()` through the Django wrapper (`django/db/backends/postgresql/psycopg_any.py:20-22`). The worker tries to borrow another connection while configuring the first one. With `max_size=1` and `min_size=0`, the only connection cannot become available before the checkout times out. Compose `SET ROLE` using the physical connection passed to `ensure_role()`.

- **Medium — The compatibility guidance contradicts the backend** (`docs/ref/databases.txt:270`). The documentation says psycopg2 ignores `pool`. Enabling it raises `ImproperlyConfigured` (`django/db/backends/postgresql/base.py:290-291`). Persistent connections also trigger a configuration error. Document the psycopg 3 requirement, the exception with psycopg2, and the requirement for `CONN_MAX_AGE = 0`.

- **Medium — An empty options dictionary silently disables pooling** (`django/db/backends/postgresql/base.py:205`). The documented dictionary form accepts pool options (`docs/ref/databases.txt:255-258`), but `not pool_options` treats `{}` as disabled. A configuration supplying default options therefore opens direct connections. Treat `{}` as default pool settings and use `False` or `None` to disable pooling. Apply the same distinction to the driver check and test skips.

**Standards** — 6 findings, worst is four tests failing without the optional pool package. **Spec** — 4 findings, worst is test migrations running against the original database.
