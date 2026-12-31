## Standards

### Documented standards

**Skip tests that require the optional pool package** — [tests/backends/postgresql/tests.py:236–327](tests/backends/postgresql/tests.py#L236)

The four pool tests check only `is_psycopg3`. With psycopg installed alone, the first import fails and the other three tests raise `ImproperlyConfigured`. `docs/internals/contributing/writing-code/unit-tests.txt:42–45,360–361` says tests skip when optional dependencies are missing. Guard these four tests with a `psycopg_pool` availability check.

**Check the timeout message** — [tests/backends/postgresql/tests.py:261](tests/backends/postgresql/tests.py#L261)

`docs/internals/contributing/writing-code/coding-style.txt` lines 103–110 require message assertions where possible. `self.assertRaises(PoolTimeout)` checks only the exception type. Use `assertRaisesMessage()` with a stable part of the timeout message.

**Use the public exception import** — [django/db/backends/base/base.py:20](django/db/backends/base/base.py#L20)

`docs/internals/contributing/writing-code/coding-style.txt` lines 206–213 call for convenience imports. Django exports `ProgrammingError` from `django.db`. Move `ProgrammingError` into the existing `django.db` import.

**Avoid “we” in comments** — [django/db/backends/postgresql/base.py:225–236](django/db/backends/postgresql/base.py#L225)

`docs/internals/contributing/writing-code/coding-style.txt` line 93 discourages “we” in comments. The pool initialization comments and `tests/backends/postgresql/tests.py:28` use it. Reword these comments in the imperative.

### Judgment calls

**Possible Duplicated Code** — [tests/backends/postgresql/tests.py:25–26](tests/backends/postgresql/tests.py#L25)

`new_connection = connection.copy(alias)` already deep-copies the settings in `django/db/backends/base/base.py:789`. The subsequent `copy.deepcopy(connection.settings_dict)` repeats that work. Remove the second copy.

**Possible Duplicated Code** — [tests/backends/postgresql/tests.py:279–346](tests/backends/postgresql/tests.py#L279)

Six tests repeat `new_connection = no_pool_connection(alias="default_pool")` and most immediately set `new_connection.settings_dict["OPTIONS"]["pool"] = True`. Each test has to manage the shared alias and cleanup. Extract a helper that accepts pool options and registers cleanup once.

**Possible Mysterious Name** — [tests/backends/postgresql/tests.py:349](tests/backends/postgresql/tests.py#L349)

`test_connect_pool_setting_ignored_for_psycopg2` expects `ImproperlyConfigured`, so the name describes the opposite outcome. Rename it to `test_psycopg2_rejects_pooling` if rejection is intended.

## Spec

The PR title supplies the requirement. The packet includes only a URL for issue #33497. This review used source inspection because no live PostgreSQL server was available.

**High · Role configuration can exhaust the pool** — [django/db/backends/postgresql/base.py:101](django/db/backends/postgresql/base.py#L101)

“Added connection pool support for PostgreSQL.” `ops.compose_sql()` calls `mogrify()` through the Django wrapper’s `cursor()`. That requests another connection while the pool worker is still configuring the first one. With `assume_role` and `max_size=1`, checkout times out. Compose and execute `SET ROLE` using the supplied psycopg connection.

**High · Tests can run against the original database** — [django/db/backends/postgresql/base.py:237–241](django/db/backends/postgresql/base.py#L237)

“Added connection pool support for PostgreSQL.” The cache uses only the alias. If a query opens the pool before test setup, `django/db/backends/base/creation.py:64–66` returns the connection to that pool and changes `NAME`. Migrations and tests can then reuse connections to the original database. With `--keepdb`, teardown also skips `_destroy_test_db()` and its pool cleanup. Close and evict the pool before switching to the test database and before restoring the original name, including with `--keepdb`.

**Medium · An empty options dictionary disables pooling** — [django/db/backends/postgresql/base.py:205](django/db/backends/postgresql/base.py#L205)

“Added connection pool support for PostgreSQL.” The documented dictionary form allows `pool={}`, but `not pool_options` takes the unpooled path. Requests silently open direct connections. Treat `{}` as default pool options and use `False` or `None` to disable pooling.

**Medium · The psycopg2 behavior contradicts the documentation** — [docs/ref/databases.txt:269–271](docs/ref/databases.txt#L269)

“Added connection pool support for PostgreSQL.” The docs say psycopg2 ignores `pool`, but `django/db/backends/postgresql/base.py:291–292` raises `ImproperlyConfigured`. A normal `cursor()` can even try to import `psycopg_pool` first through `close_if_health_check_failed()`. Check the driver before pool creation and align the documentation and test with the chosen behavior.

**Standards — 7 findings**, worst is the test failures without the optional pool package. **Spec — 4 findings**, worst is migrations and tests running against the original database.
