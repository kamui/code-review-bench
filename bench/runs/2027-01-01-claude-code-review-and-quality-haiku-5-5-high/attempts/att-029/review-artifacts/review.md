# Code review: django/django#17914 — Added connection pool support for PostgreSQL

**Reviewed ref:** `fad334e1a9b54ea1acb8cce02a25934c5acfe99f` (`review-head`), against base `bcccea3ef31c777b73cba41a6255cd866bf87237` (`main`, also the merge base). Before the review the clone was clean (`git status --short` empty) and `HEAD` matched the PR head. It was still clean after the review.

**Scope:** 8 files, +325 / −44 (`git diff main...review-head`). Backend source, docs, tests, and `tests/requirements/postgres.txt`.

## Merge recommendation

**Request changes.** One required item: the new docs contradict the psycopg2 behaviour (finding 1). There are no Critical items. Every other finding is optional. Once the docs are corrected the change improves code health, and I would approve it.

## Findings

Ordered by leverage. Required items have no prefix, and each comment carries its label.

### 1. `docs/ref/databases.txt:271` (required)

**`docs/ref/databases.txt:271`** — The new docs say the pool option "is ignored with ``psycopg2``", but the code raises `ImproperlyConfigured("Database pooling requires psycopg >= 3")` (`django/db/backends/postgresql/base.py:292`), and `test_connect_pool_setting_ignored_for_psycopg2` asserts that raise (`tests/backends/postgresql/tests.py:349`). Correct the docs to say psycopg2 raises `ImproperlyConfigured`, and rename the test to match. A psycopg2 user who follows the docs and sets `"pool": True` gets an exception at first connect instead of the documented no-op.

### 2. `django/db/backends/postgresql/base.py:228` (consider)

**`django/db/backends/postgresql/base.py:228`** — **Consider:** Pooled connections have no `reset` callback, so psycopg_pool's default reset only rolls back an open transaction. Session-level state that application code sets, such as `SET TIME ZONE`, `SET ROLE` or `SET search_path`, survives into the next checkout, which may belong to another request or tenant. Without pooling, the connection normally closes at the end of the request (`CONN_MAX_AGE=0`), so this exposure is new. Consider passing a `reset` callback that reapplies the Django configuration or runs `RESET ALL`. Missing test: one that sets a session variable in one checkout and checks it after the next checkout.

### 3. `django/db/backends/postgresql/base.py:200` (consider)

**`django/db/backends/postgresql/base.py:200`** — **Consider:** `_connection_pools` is a class-level dict keyed only by alias, so `pool` returns the pool built from the options in effect when it was first created. A later change to `OPTIONS["pool"]` or `CONN_HEALTH_CHECKS` is ignored until `close_pool()` runs. The test helper `no_pool_connection()` works around this by copying settings and turning the pool off, and its comment says "we cannot easily change the pool connections". Consider keying the registry on the alias and the options, or invalidating it in the `setting_changed` path. Failure case: if `CONN_HEALTH_CHECKS` is set to True after the pool exists without a `close_pool()`, the pool's `_check` stays None and the health check is silently not applied.

### 4. `django/db/backends/postgresql/base.py:395` (consider)

**`django/db/backends/postgresql/base.py:395`** — **Consider:** `_close()` returns a pooled connection through `self.connection._pool.putconn(...)`, which uses `_pool`, an attribute psycopg_pool sets on its connections (`psycopg_pool/pool.py:284` in 3.3.3) but does not document. The tests also read the private `pool._check` (`tests/backends/postgresql/tests.py:318`). Consider keeping a reference to the pool that issued each connection, for example when `connect()` calls `getconn()`. If a psycopg_pool release stops setting `_pool`, every close of a pooled connection raises `AttributeError`, and connections are never returned to the pool.

### 5. `django/db/backends/postgresql/base.py:98` (consider)

**`django/db/backends/postgresql/base.py:98`** — **Consider:** `DatabaseWrapper.ensure_role()` (in `main`, `django/db/backends/postgresql/base.py:298`) is removed and replaced by a module-level `ensure_role(connection, ops, role_name)`. Code that calls or overrides `connection.ensure_role()` now gets an `AttributeError`, and the release note does not mention it. Confirm nothing outside Django relied on the method, and note the removal in `docs/releases/5.1.txt` if it could have been used.

### 6. `docs/ref/databases.txt:271` (optional)

**`docs/ref/databases.txt:271`** — **Optional:** The docs do not say that any `CONN_MAX_AGE` other than 0 is rejected when a pool is used (`django/db/backends/postgresql/base.py:211`, `ImproperlyConfigured("Pooling doesn't support persistent connections.")`), or that `CONN_HEALTH_CHECKS` is handed to the pool's `check`. Users will meet the first on their first run. Add both to the docs section.

### 7. `django/db/backends/postgresql/base.py:391` (nit)

**`django/db/backends/postgresql/base.py:391`** — **Nit:** `close_pool()` (`django/db/backends/postgresql/base.py:244`) and `_close()` read `self.pool`, which builds and registers a new unopened `ConnectionPool` whenever the registry has no entry. In `_close()` this happens right after `ensure_timezone()` has removed the entry (`:362-364`), so a pool is created only to return a connection to the pool that already owns it. A probe confirmed that reading `self.pool` builds and registers a pool. It is harmless, but checking the registry directly, or using the connection's own pool on the return path, avoids the side effect.

### 8. `django/db/backends/postgresql/base.py:370` (nit)

**`django/db/backends/postgresql/base.py:370`** — **Nit:** The comment on `_configure_connection` says the function must not access anything on `self` except variables, but its body reads `self.ops`, `self.timezone_name` and `self.settings_dict`. Name the state it must not touch (for example `self.connection`), so the next editor knows the actual constraint.

### 9. `django/db/backends/base/base.py:274` (fyi)

**`django/db/backends/base/base.py:274`** — **FYI:** The new `ensure_connection` guard runs for every backend, but it fires only when `connection` is None inside an atomic block with `closed_in_transaction` set. Base `close()` never sets `connection` to None in that state, so only the pool's `_close()` path reaches it. Non-pool backends see no behaviour change.

## Five-axis summary

- **Correctness:** Pool creation, checkout, timezone and role configuration on new connections, health-check delegation, and the atomic-block guard all read correctly. The gaps are the docs contradiction (1) and session state surviving checkout (2).
- **Readability & simplicity:** Module-level `ensure_timezone` / `ensure_role` helpers replacing methods are clearer. The `_configure_connection` comment is inaccurate (8). The two-branch `_close()` is dense but follows.
- **Architecture:** The pool registry is class-level and alias-keyed (3). The code reaches into psycopg_pool internals (4). The `ensure_role` method is removed (5). Feature logic stays in the PostgreSQL backend apart from the small guard in `base.py` (9).
- **Security:** No new secret handling; connection kwargs, including the password, are passed to psycopg as before. The only security-relevant item is state leaking across pooled checkouts (2).
- **Performance:** The pool removes per-request connection setup, which is its purpose. `self.pool` is cheap per access, and `close_pool()` runs only on setting changes. No N+1 queries or unbounded loops.

## Pre-existing problems vs regressions

Every finding above is introduced by this change. No pre-existing defect is reported. The `ensure_connection` guard (9) is new behaviour, but it is unreachable for non-pool backends.

## Verification

- **Test suite: not run.** The new pool tests are PostgreSQL-only and psycopg3-only. No PostgreSQL server is provisioned here, so they would skip.
- **Offline probe, run:** I built a `DatabaseWrapper` with no database. Results: `.pool` builds an unopened `ConnectionPool`; the property is idempotent; `close_pool()` clears the registry; `get_connection_params()` does not remove `pool` from settings; and `CONN_MAX_AGE=10` raises `ImproperlyConfigured("Pooling doesn't support persistent connections.")`. These match the code and the tests. The probe script is in the work directory, not the clone.
- **Condition-inversion (mutation) experiment: not performed.** The task does not explicitly permit testing a disposable copy, and the pool tests cannot run without PostgreSQL. So I have no evidence on whether the tests catch a mutated condition. Missing test cases to add: session state across checkouts (2); an option change without `close_pool()` (3).
- **Skill workers: none spawned.** The review was done inline on the checkout.

## Notes

- Findings 1 through 9 are the full reported set. Severity labels follow the skill: *required* (no prefix), *Consider*, *Optional*, *Nit*, *FYI*.
- Line numbers refer to the reviewed ref `fad334e1a9b54ea1acb8cce02a25934c5acfe99f`.
