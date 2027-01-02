# Code review: `main...review-head` (django/django#17914, "Refs #33497 -- Added connection pool support for PostgreSQL.")

Fixed point: `main` (`bcccea3ef3`). Head: `review-head` (`fad334e1a9`). Commits: `fad334e1a9 Refs #33497 -- Added connection pool support for PostgreSQL.` Diff: `git diff main...review-head` (8 files). No untracked files.

Spec source: the packet contains no issue text for #33497 and no PR body. The Spec reviewer therefore used the commit/PR title as the only requirement, plus the diff's own docs (`docs/ref/databases.txt`, `docs/releases/5.1.txt`). Treat the Spec axis as provisional: it tests the title-level requirement, not the ticket.

## Standards

Checked against `CONTRIBUTING.rst`, `docs/internals/contributing/writing-code/coding-style.txt`, `unit-tests.txt`, `submitting-patches.txt`, and `docs/internals/contributing/writing-documentation.txt`, plus the smell baseline. Line numbers refer to `review-head`. The release note, `versionadded`, test assertion style and commit format comply.

**Documented standards (hard violation, minor)**

- `django/db/backends/postgresql/base.py:225`: `# Ensure we run in autocommit, Django properly sets it later on.` Breaks "avoid use of 'we' in comments" (`coding-style.txt`).
- `django/db/backends/postgresql/base.py:236`: `# parallel. Since we do not open the pool during it's init above,` Same "we" rule. Also "it's" should be "its".
- `tests/backends/postgresql/tests.py:28`: `# of a hack, but we cannot easily change the pool connections.` Same "we" rule.

Pre-existing "we" comments (`base.py:104,176,453`, `tests.py:193`) are outside the diff and not reported.

**Smell baseline (judgement calls)**

- **Data Clumps**, `django/db/backends/postgresql/base.py:89` and `:98`, with call sites at `:367`, `:376`, `:381`: `ensure_timezone(connection, ops, ...)` and `ensure_role(connection, ops, ...)` always travel with the same `(connection, ops)` pair. Bundle them into one per-connection object or pass that. → bundle them into one type, pass that.
- **Mysterious Name**, `base.py:362-367`, `DatabaseWrapper.ensure_timezone`: shares its name with the module-level `ensure_timezone` at `:89` but also calls `self.close_pool()` at `:364`, a pool teardown a reader would not expect. It is called from `django/test/signals.py:82` on a setting change. → rename it, or move the pool close out of it.
- **Mysterious Name / hidden side effect**, `base.py:203` (`pool` property) and `:243-246` (`close_pool`): `close_pool()` tests `if self.pool:`, and the property builds and caches a `ConnectionPool` on first access. Closing a never-used pooled alias therefore builds a pool and immediately deletes it. → name or document the side effect.
- **Repeated Switches**, `base.py:244`, `:345`, `:391`, `:404`, `:502`: the pooled-vs-direct branch (`if self.pool:` / `not self.pool`) recurs in `close_pool`, `connect`, `_close`, `init_connection_state`, and `close_if_health_check_failed`. → one shared pool-or-direct strategy in place of five checks.
- **Message Chain**, `base.py:395`, `self.connection._pool.putconn(self.connection)`: reaches into psycopg_pool's private `_pool`. The comment gives the reason (the pool may be replaced on settings change). → hide the walk behind one method on the pool side.
- **Primitive Obsession**, `base.py:204` and `:214`: `OPTIONS["pool"]` is a bool-or-dict union normalised by `if pool_options is True: pool_options = {}`. → a small config type that normalises once.
- **Comment contradicts code**, `base.py:370-376`, `_configure_connection`: the comment says it "does not access anything on self aside from variables", but the body reads `self.ops`, `self.timezone_name`, and `self.settings_dict`. Fix the comment or the code. (Not a listed smell.)
- **Shotgun Surgery (low)**, `creation.py:61` and `:90`, with `base.py:364`: pool invalidation now lives in three places. A change to when pools are invalidated touches all three.
- **Duplicated Code (low)**, `django/db/backends/postgresql/features.py:97`: `self.connection.settings_dict["OPTIONS"].get("pool")` repeats the lookup at `base.py:204`. The literal `"pool"` key now appears in both files.
- **Mysterious Name / docs contradict behaviour**, `docs/ref/databases.txt:271` ("and is ignored with ``psycopg2``"): `base.py:291-292` raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")`. Documented behaviour and code disagree. (Not a listed smell.)
- **Mysterious Name**, `tests/backends/postgresql/tests.py:24`, `no_pool_connection(alias=None)`: the name describes the default, but callers at `:240`, `:279`, `:289`, `:313`, `:330`, `:341` use it to build pooled connections. → rename, e.g. `copy_connection`.
- **Duplicated Code**, `tests/backends/postgresql/tests.py:240-242`, `:279-280`, `:289-290`, `:313-314`, `:330-331`, `:341-342`, and the `close_pool()` try/finally blocks at `:275`, `:284`, `:309`, `:320`, `:326`: the same setup (`no_pool_connection(alias="default_pool")` plus setting `OPTIONS["pool"]`) and teardown repeat six times around a magic alias. → extract a helper.
- **Mysterious Name**, `tests/backends/postgresql/tests.py:349`, `test_connect_pool_setting_ignored_for_psycopg2`: the name says the setting is "ignored", but the body asserts `ImproperlyConfigured` is raised. The name agrees with the docs and the assertion disagrees with both, so one of the three is wrong.

**Baseline smells with no findings:** Feature Envy, Middle Man, Refused Bequest, Speculative Generality. Shotgun Surgery has only the weak case above.

## Spec

Spec used: the title "Refs #33497 -- Added connection pool support for PostgreSQL.", plus `docs/ref/databases.txt` ("Connection pool") and `docs/releases/5.1.txt`. No issue text was available, so nothing beyond those is assumed.

**(a) Requirements missing or partial**

1. **Pool option is not validated.** `django/db/backends/postgresql/base.py:216-222` passes `OPTIONS["pool"]` straight into `ConnectionPool(**pool_options)`. Only `CONN_MAX_AGE` is validated (`:209-212`). An unknown key, or a non-dict such as `"pool": "yes"`, fails with a raw `TypeError` at first connect rather than `ImproperlyConfigured`. Confidence: medium. This rests on the reviewer's inference that settings should be validated up front.
2. **Pool lifecycle at shutdown.** `base.py:200` (`_connection_pools`) is process-wide and keyed by alias. Pools are closed only on timezone change and test-DB create/destroy (`close_pool` callers). `close()` returns connections to the pool correctly (`_close`, `:388-398`), but nothing closes the pools on connection close or process exit. Confidence: low. Inferred from code, not docs.

**(b) Behaviour not asked for (scope creep)**

1. **`django/db/backends/base/base.py:273-277`** adds `ensure_connection()` raising `ProgrammingError("Cannot open a new connection in an atomic block.")` when `in_atomic_block and closed_in_transaction`. It runs for every backend (SQLite, MySQL, Oracle too), is not pool-specific, and is not in the release note or pool docs. The only test is PostgreSQL-only (`test_cannot_open_new_connection_in_atomic_block`). Confidence: high that it is outside the PostgreSQL scope. Whether it is desirable is a separate question.
2. **`django/db/backends/base/base.py` / `postgresql/base.py:489-491`**: `is_usable()` now returns `False` when `self.connection is None`. Small and unrelated. Confidence: low.

**(c) Implemented, but wrong or inconsistent**

1. **Empty dict silently disables pooling.** `base.py:205` is `if self.alias == NO_DB_ALIAS or not pool_options: return None`, and `:291` uses `if pool_options and not is_psycopg3`. So `OPTIONS = {"pool": {}}` returns no pool and falls back to a plain connection with no error. The docs say the option is "a dict to be passed to ConnectionPool, or to True to use the ConnectionPool defaults". An empty dict is a valid dict and should mean pool with defaults. Confidence: high that the behaviour is as described; medium that it contradicts the spec, since the spec is only the docs' wording.
2. **psycopg2 behaviour contradicts the docs.** `docs/ref/databases.txt:271` says the option "is ignored with ``psycopg2``". The code raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")` at `base.py:291-292`. The test `test_connect_pool_setting_ignored_for_psycopg2` is named "ignored" but asserts the raise. Confidence: high that docs and code disagree. The diff does not settle which side is intended.
3. **`_configure_connection` breaks its own comment.** `base.py:369-376` says it "does not access anything on self aside from variables", but it reads `self.ops`, `self.timezone_name`, and `self.settings_dict`. It runs on psycopg_pool worker threads. Confidence: low; whether this causes a real race is not verified.
4. **Private psycopg_pool attribute and closed-pool edge case.** `base.py:395` calls `self.connection._pool.putconn(...)`, a private psycopg_pool attribute. If `close_pool()` has already closed the pool while a connection is checked out, `putconn` targets a closed pool. Not verified against psycopg_pool's behaviour. Confidence: low.
5. **`close_pool()` can create a pool just to close it.** `base.py:243-246` tests `if self.pool:`, and the `pool` property builds and caches a pool if none exists. `ensure_timezone()` (`:364`) calls `close_pool()` unconditionally, so a settings change can construct a pool only to close it. Confidence: medium. Wasteful rather than wrong.

## Summary

- **Standards:** 16 findings (3 documented-standard hard violations, minor; 13 smell judgement calls). Worst within this axis: the hidden pool teardown in `ensure_timezone` at `base.py:362` (Mysterious Name with a side effect).
- **Spec:** 9 findings (2 in (a), 2 in (b), 5 in (c)), all against the title-level requirement. Worst within this axis: an empty `OPTIONS["pool"]` dict silently disables pooling at `base.py:205` (confidence high in the behaviour, medium in the spec contradiction).
