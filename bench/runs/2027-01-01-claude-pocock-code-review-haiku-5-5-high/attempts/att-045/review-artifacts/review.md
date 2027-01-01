# Code review: `main...review-head` (django/django#17914, fixed point `main` = `bcccea3ef3`)

Commits: `fad334e1a9 Refs #33497 -- Added connection pool support for PostgreSQL.`

## Standards

Standards sub-agent (claude-haiku-5-5, high). Read the repo standards (`CONTRIBUTING.rst`, `docs/internals/contributing/writing-code/coding-style.txt`, `unit-tests.txt`, `submitting-patches.txt`, `docs/internals/contributing/writing-documentation.txt`) and the smell baseline. Line numbers are in the new file. Nothing was run.

### (a) Documented-standard breaches

**1. `assertRaises` instead of `assertRaisesMessage`** (hard, minor)
- File: `tests/backends/postgresql/tests.py`, line 261
- Standard: `docs/internals/contributing/writing-code/coding-style.txt`, Python style: "In tests, use `assertRaisesMessage` … instead of `assertRaises` so you can check the exception or warning message."
- Quote: `with self.assertRaises(PoolTimeout):`
- Why it matters: the test passes on any `PoolTimeout`, so it would not catch a different timeout path. Use `assertRaisesMessage(PoolTimeout, <message>)`.

**2. "we" in comments** (hard, minor; the guide says "avoid", with an explicit example)
- `django/db/backends/postgresql/base.py:225`: `# Ensure we run in autocommit, Django properly sets it later on.`
- `django/db/backends/postgresql/base.py:236`: `# parallel. Since we do not open the pool during it's init above,` (also "it's" should be "its")
- `tests/backends/postgresql/tests.py:28`: `# of a hack, but we cannot easily change the pool connections.`
- Standard: coding-style.txt, Python style: "Avoid use of 'we' in comments, e.g. 'Loop over' rather than 'We loop over'."

**Not a breach, checked:** no new comment line exceeds 79 characters, and the new docs lines are within 80. Everything else the tooling enforces is out of scope. The release note, `versionadded`, the regression tests and the single squashed commit are all present. The `psycopg` and `psycopg:` link targets and the two skip-list test names referenced in `features.py` all exist.

### (b) Baseline smells and judgement calls

**3. Docs contradict the code for psycopg2** (judgement; the standards do not cover accuracy)
- `docs/ref/databases.txt`, line 271: "…and is ignored with ``psycopg2``."
- `django/db/backends/postgresql/base.py`, lines 291–292: `if pool_options and not is_psycopg3: raise ImproperlyConfigured("Database pooling requires psycopg >= 3")`
- The test `test_connect_pool_setting_ignored_for_psycopg2` asserts that the connection raises, so its name contradicts what it checks (Mysterious Name).
- Fix: document the `ImproperlyConfigured` error, and rename the test.

**4. `DatabaseWrapper.ensure_timezone` hides a pool close; its name collides with a module function** (Mysterious Name; also Middle Man)
- `django/db/backends/postgresql/base.py`, lines 362–367: `def ensure_timezone(self): self.close_pool() …; return ensure_timezone(self.connection, self.ops, self.timezone_name)`
- The method name reads as a pure check, but it closes the pool first. It is the hook that `django/test/signals.py:82` calls on `TIME_ZONE` changes. It also shares its name with the module-level `ensure_timezone(connection, ops, timezone_name)` at line 89, and it is now mostly a delegate.
- Fix: move the `close_pool()` call to the signal path, or give it a name that says it closes the pool. Rename the module-level helper (for example, `_set_session_timezone`).

**5. Pooled-vs-direct branching repeated, and the pool option is looked up in two places** (Repeated Switches; Duplicated Code)
- `if self.pool` appears at `postgresql/base.py:244` (`close_pool`), `:345` (`connect`), `:391` (`_close`) and `:502` (`close_if_health_check_failed`). `init_connection_state` (line 401) has `not self.pool` in its body.
- Pool detection is duplicated: `postgresql/base.py:204` `self.settings_dict["OPTIONS"].get("pool")` and `postgresql/features.py:97` `self.connection.settings_dict["OPTIONS"].get("pool")`.
- `close_pool` (line 243) also builds a pool object just to close it when none exists, because `self.pool` is a property that constructs on access.
- Fix: one `is_pool_enabled` check (or a single `pool` accessor) shared by all five sites and by `features.py`.

**6. Pool lifecycle is mixed into `postgresql/base.py`** (Divergent Change)
- The same class now changes for pool creation and lifecycle, connection configuration, timezone and role setup, connection state, and health checks. The pool logic (`pool`, `close_pool`, `_close`) could live in its own module, with the wrapper delegating.

**7. Module helpers share a `(connection, ops)` clump and reach into it** (Feature Envy; Data Clumps)
- `postgresql/base.py`, lines 89 and 98: `ensure_timezone(connection, ops, timezone_name)` and `ensure_role(connection, ops, role_name)` both take `(connection, ops)` and call `connection.info`, `connection.cursor()`, `ops.set_time_zone_sql()` and `ops.compose_sql()`.
- The extraction exists because the pool's `configure` callback must not touch `self`, which is a real constraint. Still, a small object (or a function on `ops`) would carry the clump.

**8. `_configure_connection`'s return value and its comment** (Mysterious Name)
- `postgresql/base.py`, line 383: `return commit_role or commit_tz`. The name does not say that the boolean means "the caller must commit". `init_connection_state` branches on it.
- The comment at lines 370–372 says the function "does not access anything on self aside from variables". Lines 376 and 380 read `self.timezone_name`, `self.ops` and `self.settings_dict`, so the comment is inaccurate.

**9. Private psycopg_pool internals reached through a chain** (Message Chain)
- `postgresql/base.py`, line 395: `self.connection._pool.putconn(self.connection)`. This depends on a private attribute of psycopg_pool. The test `test_pooling_health_checks` similarly asserts on `new_connection.pool._check`.

**10. Pool option is a bool, a dict, or a falsy value** (Primitive Obsession; a real bug, outside my axis)
- `postgresql/base.py`, line 205 (`if self.alias == NO_DB_ALIAS or not pool_options: return None`) and line 291 (`if pool_options and not is_psycopg3`) both test truthiness.
- Failure: `"pool": {}` is a dict, which the docs say is "passed to ConnectionPool", but it is falsy, so pooling is silently disabled and the psycopg2 error is skipped. Checking `is None` or `is False` would fix it.

**11. Backend-agnostic guard added to `BaseDatabaseWrapper`, motivated only by pooling** (Divergent Change)
- `django/db/backends/base/base.py`, line 274: `if self.in_atomic_block and self.closed_in_transaction: raise ProgrammingError("Cannot open a new connection in an atomic block.")`
- It is not gated on pool, and the only test is PostgreSQL-with-pool. On non-pooled backends, `close()` inside an atomic block leaves `self.connection` set (`base.py:352–359`), so the guard is normally unreachable there. Risk is low, but the base-class change should carry a base-level test or be gated.

**12. Test helper churn and repeated setup** (Duplicated Code)
- `tests/backends/postgresql/tests.py`, lines 24–31: `no_pool_connection()` replaces `connection.copy()` at 12 existing call sites. Its comment calls it "kind of a hack". Nothing in this diff enables pooling for the suite, so the need for the helper in pre-existing tests is not shown.
- The `new_connection = no_pool_connection(alias="default_pool")` / set `OPTIONS["pool"]` / `try … finally: close_pool()` pattern repeats about six times in the new tests. A context manager or fixture would remove the repetition.

### Counts

| Category | Count |
|---|---|
| Hard violation (documented standard) | 2 (assertRaises; "we" in comments) |
| Judgement call: Mysterious Name | 2 |
| Judgement call: Repeated Switches | 1 |
| Judgement call: Divergent Change | 2 |
| Judgement call: Feature Envy / Data Clumps | 1 |
| Judgement call: Message Chain | 1 |
| Judgement call: Primitive Obsession | 1 |
| Judgement call: Duplicated Code | 1 |
| Judgement call: docs accuracy (no standard covers it) | 1 |
| **Total** | **12** |

## Spec

No spec available. The packet gives only the PR title, the commit message ("Refs #33497 -- Added connection pool support for PostgreSQL.") and a link to ticket #33497 with no issue text. A URL alone is not a spec, and no matching spec file exists under `docs/`, `specs/` or `.scratch/`. The Spec sub-agent was skipped.

## Summary

Standards: 12 findings (2 hard, 10 judgement calls). Worst Standards issue: #10, where `"pool": {}` is falsy and silently disables pooling (a behaviour bug, outside this axis but reported by the sub-agent). Spec: skipped, no spec available.
