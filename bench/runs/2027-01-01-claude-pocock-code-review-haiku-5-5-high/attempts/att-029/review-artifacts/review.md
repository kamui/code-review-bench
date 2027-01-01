## Standards

Scope: `main...review-head` (commit `fad334e1a9`, "Refs #33497 -- Added connection pool support for PostgreSQL."). Paths are repo-relative. Line numbers are in the new file. Standards sources read: `CONTRIBUTING.rst`, `docs/internals/contributing/writing-code/coding-style.txt`, `unit-tests.txt`, `submitting-patches.txt`, `docs/internals/contributing/writing-documentation.txt`. Formatting enforced by tooling was skipped. No tests were run.

**Hard violations of documented standards**

1. **`django/db/backends/base/base.py:20`**: `ProgrammingError` is imported from `django.db.utils`. Line 14 already imports from `django.db` (`DEFAULT_DB_ALIAS, DatabaseError, NotSupportedError`), and `django/db/__init__.py` exports `ProgrammingError`. Standard: `coding-style.txt`, Imports, "Use convenience imports whenever available." Fix: add `ProgrammingError` to the line-14 import and drop it from line 20.

2. **`django/db/backends/postgresql/base.py:225` and `:236`**: comments use "we" ("Ensure we run in autocommit", "Since we do not open the pool"). Line 236 also has "it's init", which should be "its init". Standard: `coding-style.txt`, Python style, "Avoid use of 'we' in comments." Fix: "Ensure the pool runs in autocommit mode" and "Since the pool is not opened during its init above".

3. **`tests/backends/postgresql/tests.py:28`**: comment "but we cannot easily change the pool connections". Same standard as item 2. Fix: rephrase without "we".

4. **`tests/backends/postgresql/tests.py:261`**: `with self.assertRaises(PoolTimeout):`. Standard: `coding-style.txt`, Python style, "In tests, use `assertRaisesMessage` … instead of `assertRaises`." Fix: `assertRaisesMessage(PoolTimeout, <message substring>)`.

5. **`docs/ref/databases.txt:270-271`** says the pool option "is ignored with `psycopg2`". The code does the opposite: `django/db/backends/postgresql/base.py:292` raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")`. The test `tests/backends/postgresql/tests.py:349`, `test_connect_pool_setting_ignored_for_psycopg2`, asserts that raise, so its name is also wrong. This is a factual error in the docs, not a numbered style rule. Fix: document the `ImproperlyConfigured` error under psycopg2, and rename the test (e.g. `test_connect_pool_raises_for_psycopg2`).

**Judgement calls (Fowler smell baseline; no repo standard overrides them)**

6. **Repeated Switches / Mysterious Name**: `django/db/backends/postgresql/base.py:244`, `:345`, `:391`, `:404`, `:502` all branch on `if self.pool` / `not self.pool`. The `pool` property at `:203` is a lazy constructor, so each predicate call can build a `ConnectionPool` or raise. `close_pool()` at `:243-246` is the clearest case: if no pool exists yet, it creates one only to close it. `ensure_timezone()` at `:362-364` calls `close_pool()` before its own `None` check, so a timezone check can raise even when nothing is pooled. Fix: split a side-effect-free `uses_pool` predicate from the getter, and have `close_pool` just pop and close an existing entry.

7. **Mysterious Name**: `django/db/backends/postgresql/base.py:89` defines a module-level `ensure_timezone`. The method at `:362` has the same name, delegates to it, and now also silently closes the pool at `:363`. Fix: rename the module helpers (e.g. `_set_session_timezone`, `_set_session_role`), and make the pool close explicit in the method's name or move it out.

8. **Duplicated Code**: `django/db/backends/postgresql/base.py:89-105`. `ensure_timezone` and `ensure_role` share the shape "guard, `with connection.cursor()`, execute, return True, else return False". Fix: one helper that takes the SQL and parameters and is called from both.

9. **Message Chain / Feature Envy**: `django/db/backends/postgresql/base.py:395`, `self.connection._pool.putconn(self.connection)`, reaches into psycopg's private `_pool` attribute. The comment at `:387-389` says the issuing pool may differ from `self.pool`. Fix: record the issuing pool when the connection is checked out, and return it through one helper method so the wrapper does not walk `_pool`.

10. **Shotgun Surgery (design cause)**: `_connection_pools = {}` at `django/db/backends/postgresql/base.py:200` is keyed by alias alone. Because of that, about 14 test call sites changed from `connection.copy()` to `no_pool_connection()`. The helper's comment at `tests/backends/postgresql/tests.py:27-28` calls it "kind of a hack". Fix: key the cache by alias plus the pool-relevant connection parameters, so copies stop sharing pools and the helper can go.

11. **Duplicated Code (tests)**: `tests/backends/postgresql/tests.py:237` onward. Several new tests repeat the same shape: `no_pool_connection(alias="default_pool")`, set `OPTIONS["pool"]`, `try` / `finally: close_pool()`. Fix: a small context manager or helper that yields a configured pooled connection and closes it.

12. **Data Clumps (low)**: `connection, ops` are passed together to `ensure_timezone(connection, ops, …)` at `django/db/backends/postgresql/base.py:89` and `ensure_role(connection, ops, …)` at `:98`. Fix: fold them into item 8's helper, or make the helpers methods that read `ops` from the wrapper.

**Checked and conforming**

- The `.. versionadded:: 5.1` block in `docs/ref/databases.txt` follows the documented form in `writing-documentation.txt`.
- The release-note entry in `docs/releases/5.1.txt` is in the correct section.
- The `postgresql-pool` label and the `psycopg` link target resolve.
- The `features.py` skip keys point at test names that exist in `tests/backends/base/test_base.py`.
- The new test code uses `assertIsNone`, `assertIsNotNone` and `assertRaisesMessage` as documented.
- The commit subject follows the `Refs #ticket -- Summary.` form. It was not checked against `committing-code.txt`, which was not in the source list.

## Spec

No spec available. The packet carries the linked issue number (#33497) and the PR title only, with no issue text or requirements, and no matching spec file exists under `docs/`, `specs/` or `.scratch/`. The Spec axis was skipped.

## Summary

- Standards: 12 findings (5 hard violations, 7 judgement calls). Worst within the axis: item 5, the docs state the pool option is ignored under psycopg2, but the code raises `ImproperlyConfigured`.
- Spec: 0 findings (skipped: no spec available).
