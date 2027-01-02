Solid feature, clear tests for the happy path. Findings, most severe first (no PostgreSQL server available: pool items checked by reading + offline `ConnectionPool(open=False)`; L274 reproduced on sqlite).

`django/db/backends/base/base.py:L274-277`: 🔴 bug: new guard bricks any backend with `AUTOCOMMIT=False`. `Atomic.__exit__` (transaction.py L309-311) leaves `connection=None`, `in_atomic_block=True`, `closed_in_transaction=True` after a close inside `atomic()` (explicit `close()` or failed rollback on dropped conn), so every later `ensure_connection()` raises `ProgrammingError` forever; `main` reconnects. Reproduced on sqlite file DB: `with atomic(): connection.close()` then `connection.cursor()`. Reset `in_atomic_block`/`closed_in_transaction` in that `__exit__` branch, or limit guard to pooled PostgreSQL.

`django/db/backends/postgresql/base.py:L208`: 🔴 bug: pool cached by alias only, never invalidated when `settings_dict` mutates. `create_test_db()` and `setup_worker_connection()` rewrite `NAME` then `close()` (= `putconn`), so an already-built pool keeps serving the old DB: any connection opened before test setup (query in `ready()`/import) → migrate/flush/tests run on the real DB; forked parallel workers reuse parent pool instead of their clone. Checked offline: after `settings_dict["NAME"]="test_prod"`, `connection.pool.kwargs["dbname"]` still `"prod"`. Call `close_pool()` wherever `NAME` is swapped, or key/validate pool on conn params.

`django/db/backends/postgresql/base.py:L529-535`: 🔴 bug: `_nodb_cursor` fallback wrapper reuses `alias=self.alias` and inherits `OPTIONS["pool"]`, so it registers `_connection_pools[alias]` bound to the pre-test `NAME` and only `putconn`s on `close()`. With pool on and no access to `postgres` DB, `_create_test_db` leaves that pool behind → migrations and tests hit the real DB after `NAME` is switched. Strip `pool` from the fallback's `OPTIONS` (or `close_pool()` in the `finally`).

`django/db/backends/postgresql/base.py:L205`: 🟡 risk: `"pool": {}` is falsy → pooling silently off, though docs say a dict is passed to `ConnectionPool`. Test `pool_options is None or pool_options is False`-style instead of truthiness (same at L291).

`django/db/backends/postgresql/base.py:L243-246`: 🟡 risk: `close_pool()` goes through `self.pool`, which builds a pool just to close it and can raise `ImproperlyConfigured` (e.g. `CONN_MAX_AGE` set, `psycopg_pool` missing) from `ensure_timezone()`/`_destroy_test_db()`; `del` after a second property read raises `KeyError` when two threads close. Use `pool = self._connection_pools.pop(self.alias, None); if pool: pool.close()`.

`django/db/backends/postgresql/base.py:L369-383`: 🟡 risk: `DatabaseWrapper.ensure_role()` removed and `_configure_connection` calls module-level `ensure_timezone`/`ensure_role` (L89-105), so subclass overrides of `ensure_timezone()`/`ensure_role()` (PostgreSQL-derived third-party backends) are silently skipped or break. Keep them as methods taking `connection` (e.g. `_configure_timezone`/`_configure_role`) and call via `self`.

`django/db/backends/postgresql/base.py:L362-364`: 🟡 risk: `ensure_timezone()` now closes the alias-wide pool as a side effect, before the `self.connection is None` check and even when tz is unchanged; any runtime caller kills other threads' pool (waiters get `PoolClosed`). Move pool reset into the `setting_changed` handler path / a dedicated method.

`django/db/backends/postgresql/base.py:L232`: 🟡 risk: `check=` exists only in `psycopg_pool>=3.2`; older installs fail with bare `TypeError` at first connect. Only tests/requirements pins 3.2; docs L270 give no minimum. Validate version → `ImproperlyConfigured`, and document it.

`django/db/backends/postgresql/base.py:L233`: 🔵 nit: `**pool_options` containing `kwargs`/`open`/`configure`/`check` → raw `TypeError: got multiple values for keyword argument`. Reject reserved keys with `ImproperlyConfigured`.

`django/db/backends/postgresql/base.py:L395`: 🔵 nit: relies on private psycopg `Connection._pool`; `None` → `AttributeError` if `pool` option is truthy but the conn wasn't pool-issued. Guard on `getattr(self.connection, "_pool", None)` and fall back to `self.connection.close()`.

`docs/ref/databases.txt:L270-271`: 🟡 risk: docs say option "is ignored with `psycopg2`" but `get_connection_params()` (postgresql/base.py L290-292) raises `ImproperlyConfigured`. Fix the sentence ("requires psycopg 3") and note `CONN_MAX_AGE` must be 0 and how `CONN_HEALTH_CHECKS` maps to pool `check`.

`django/db/backends/postgresql/base.py:L501-505`: 🔵 nit: on psycopg2 the normal `cursor()` path hits `self.pool` here before `get_connection_params()`, so user sees "Did you install psycopg[pool]?" instead of "Database pooling requires psycopg >= 3". Do the `is_psycopg3` check at top of `pool`.

`tests/backends/postgresql/tests.py:L349`: 🔵 nit: `test_connect_pool_setting_ignored_for_psycopg2` asserts it raises. Rename to `..._not_supported_for_psycopg2`.

`tests/backends/postgresql/tests.py:L236-346`: 🔵 nit: pool tests gate on `is_psycopg3` only; psycopg 3 without `psycopg_pool` → errors, not skips. Add a `skipUnless` on `psycopg_pool` import.

`tests/backends/postgresql/tests.py:L329-338`: ❓ q: only flag-poking covers the atomic guard and nothing covers `close()` inside `atomic()` with a pool, `AUTOCOMMIT=False`, or `create_test_db` after a pool exists — were pooled runs of the full suite (incl. `--parallel`) done?
