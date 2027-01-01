`docs/ref/databases.txt:L271`: 🟡 risk: docs say `"pool"` is "ignored with `psycopg2`", but `get_connection_params` raises `ImproperlyConfigured` (`postgresql/base.py:L292`) and `test_connect_pool_setting_ignored_for_psycopg2` asserts the raise. Fix: docs say it raises; rename that test.

`django/db/backends/postgresql/base.py:L243`: 🟡 risk: `close_pool()` reads `self.pool`, which builds an unopened `ConnectionPool` just to close it; then `del self._connection_pools[self.alias]` is check-then-act, so concurrent callers can `KeyError`. Fix: `pool = self._connection_pools.pop(self.alias, None)`; `if pool: pool.close()`.

`django/db/backends/base/creation.py:L64`: 🟡 risk: `_connection_pools` is class-level and keyed only by alias. `create_test_db` closes the connection, then rewrites `NAME` to the test DB, and never calls `close_pool()` on the non-clone path. If the `default` pool was already built against the original `NAME`, later connects hit the original DB. Not verified, no PostgreSQL server here. Fix: call `self.connection.close_pool()` before `NAME` changes, or key pools by connection params.

`django/db/backends/postgresql/base.py:L395`: 🟡 risk: `self.connection._pool.putconn(...)` relies on psycopg_pool's private `_pool` attribute, and `psycopg-pool>=3.2.0` gives no guarantee it stays. Fix: store the pool on the wrapper at `connect()` time and call public `putconn`.

`django/db/backends/base/base.py:L274`: ❓ q: new atomic-block `ProgrammingError` lives in base, so it applies to every backend. Non-pool backends never reach it: `close()` keeps `self.connection` set inside atomic, and only the pool path (`_close` nulls it) hits this. Intended for base? If yes, add a base test; if no, move it to the PostgreSQL backend.

`django/db/backends/postgresql/base.py:L362`: 🔵 nit: `DatabaseWrapper.ensure_timezone` shares its name with module-level `ensure_timezone` (L89). Works, since method bodies resolve the global, but reads as recursion. Fix: rename module helper, e.g. `set_connection_timezone`.

`django/db/backends/postgresql/base.py:L369`: 🔵 nit: comment says the configure callback must not touch `self` "aside from variables", but body reads `self.ops`, `self.timezone_name`, `self.settings_dict`. Bound method also pins the wrapper in class-level `_connection_pools`. Fix: reword comment or pass values in.
