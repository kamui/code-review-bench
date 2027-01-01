django/db/backends/postgresql/base.py:L376-380: 🟡 risk: `_configure_connection` comment says don't touch `self`, but code reads `self.ops`, `self.timezone_name`, `self.settings_dict` from psycopg pool worker thread. `timezone_name` is cached_property that setting_changed invalidates. Snapshot those values in `pool` before `ConnectionPool(...)`, pass via closure.

django/db/backends/postgresql/base.py:L395: 🟡 risk: `self.connection._pool` is psycopg_pool private attr, only set on pooled conns. Conn opened without pool, then `OPTIONS["pool"]` enabled (e.g. override_settings) → AttributeError on close. Guard with `getattr` or record pool at `getconn()`.

django/db/backends/postgresql/base.py:L243-246: 🔵 nit: `close_pool` checks `self.pool`, which builds a new `ConnectionPool` (and can raise for `CONN_MAX_AGE`) just to close it. Check `self.alias in self._connection_pools` instead.

django/db/backends/postgresql/base.py:L362-364: ❓ q: `ensure_timezone` now closes shared pool on every call, even when timezone unchanged. Checked-out conns in other threads get closed on return. Intended? If so, say why in comment.
