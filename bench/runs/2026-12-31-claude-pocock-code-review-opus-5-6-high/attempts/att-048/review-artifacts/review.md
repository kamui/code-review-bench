# Code review: `main...review-head`

Fixed point: `main` (`bcccea3ef3`). Commit reviewed: `fad334e1a9` "Refs #33497 -- Added connection pool support for PostgreSQL."

## Standards

### Hard violations

**1. "we" used in new comments (three places)**
- **Locations:**
  - `django/db/backends/postgresql/base.py:225`: `# Ensure we run in autocommit, Django properly sets it later on.`
  - `django/db/backends/postgresql/base.py:236`: `# parallel. Since we do not open the pool during it's init above,`. "it's" should also be "its".
  - `tests/backends/postgresql/tests.py:28`: `# of a hack, but we cannot easily change the pool connections.`
- **Standard:** `docs/internals/contributing/writing-code/coding-style.txt`, Python style: "Avoid use of 'we' in comments, e.g. 'Loop over' rather than 'We loop over'."
- **Why it matters:** this is an explicit rule that flake8 and black don't catch. Older "we" comments in these files (e.g. `base.py:176`) predate the diff.
- **Fix:**
  - "Run in autocommit; Django sets the configured value later on."
  - "Since the pool isn't opened during its init above, ..."
  - "... but the pool connections cannot easily be changed."

**2. `assertRaises` used instead of `assertRaisesMessage`**
- **Location:** `tests/backends/postgresql/tests.py:261`
- **Standard:** `coding-style.txt`, Python style: use `assertRaisesMessage` instead of `assertRaises` in tests, so the exception message is checked.
  ```python
  with self.assertRaises(PoolTimeout):
      # The pool has a maximum of 2 connections.
      get_connection()
  ```
- **Why it matters:** `psycopg_pool` raises `PoolTimeout` for several conditions, including "pool initialization incomplete after ...". The test doesn't prove that pool exhaustion was the cause.
- **Fix:** `with self.assertRaisesMessage(PoolTimeout, "couldn't get a connection after"):`. That text is in the installed `psycopg_pool`; it was not checked against the 3.2.0 floor.

**3. The missing-`psycopg_pool` error path has no test**
- **Location:** `django/db/backends/postgresql/base.py:217-222`
- **Standard:** `docs/internals/contributing/writing-code/submitting-patches.txt`, patch review checklist: "Are there tests to 'exercise' all of the new code?"
  ```python
  except ImportError as err:
      raise ImproperlyConfigured(
          "Error loading psycopg_pool module.\nDid you install psycopg[pool]?"
      ) from err
  ```
- **Why it matters:** this is the error a user sees after enabling the option without the extra package. Nothing in `tests/backends` triggers it.
- **Related gaps:**
  - The pool early return in `close_if_health_check_failed()` (`base.py:502-504`) has no dedicated test.
  - The `is_usable()` `None` guard (`base.py:490-491`) has no dedicated test.
  - `assume_role` combined with a pool is untested. The role test uses `no_pool_connection()`.
  - The first two may be reached incidentally if the whole suite runs with pooling enabled.
- **Fix:** add a test with `mock.patch.dict(sys.modules, {"psycopg_pool": None})` and `assertRaisesMessage`, plus small tests for the other branches.

### Judgement calls

**4. The docs and a test name say the opposite of what the code does (possible Mysterious Name)**
- **Locations:** `docs/ref/databases.txt:270-271`, `tests/backends/postgresql/tests.py:349`, `django/db/backends/postgresql/base.py:290-292`
- **Standard:** Mysterious Name for the test. For the docs, the closest rule is the checklist item "Is there documentation for the feature". No documented rule covers accuracy explicitly, so this isn't listed as hard.
  - **Docs:** "This option requires ... and is ignored with ``psycopg2``."
  - **Test:** `def test_connect_pool_setting_ignored_for_psycopg2(self):`, which asserts that `ImproperlyConfigured` is raised.
  - **Code:** `raise ImproperlyConfigured("Database pooling requires psycopg >= 3")`. Patching `is_psycopg3` to `False` confirmed that it raises.
- **Why it matters:** a psycopg2 user following the docs gets a hard failure instead of a no-op.
- **Fix:** document that the option raises `ImproperlyConfigured` with `psycopg2`, and rename the test, e.g. `test_connect_pool_not_supported_for_psycopg2`.

**5. Undocumented constraints on the option**
- **Location:** `docs/ref/databases.txt:255-271`
- **Standard:** same checklist item on feature documentation.
- **Why it matters:** the section doesn't say that a non-zero `CONN_MAX_AGE` raises `ImproperlyConfigured` (`base.py:209-212`). It also gives no minimum `psycopg-pool` version, although `tests/requirements/postgres.txt` requires `>=3.2.0`.
- **Fix:** add a sentence for each, using `:setting:` markup for `CONN_MAX_AGE`.

**6. Mixed bare and value returns**
- **Locations:** `django/db/backends/postgresql/base.py:501-505` and `:385-399`
- **Standard:** PEP 8, via `coding-style.txt`: "Be consistent in return statements."
  ```python
  if self.pool:
      # The pool only returns healthy connections.
      return
  return super().close_if_health_check_failed()
  ```
  `_close()` likewise returns `self.connection.close()` in one branch and falls through in the other.
- **Why it's only a judgement call:** the guide says PEP 8 "is only a guide", and the base `_close()` already returns a value.
- **Fix:** drop the `return` before `super().close_if_health_check_failed()` and before `self.connection.close()`.

**7. `close_pool()` can build a pool just to close it (possible Mysterious Name)**
- **Location:** `django/db/backends/postgresql/base.py:243-246`, called from `ensure_timezone()` at `:362-364`
  ```python
  def close_pool(self):
      if self.pool:
          self.pool.close()
  ```
- **Why it matters:** `pool` reads like a plain accessor, but it validates settings, imports a package, builds a `ConnectionPool` and can raise. With pooling enabled and no pool yet, `close_pool()` constructs one; a mock confirmed this. `ensure_timezone()` also now closes the shared pool, which its name doesn't suggest.
- **Fix:** have `close_pool()` do `pool = self._connection_pools.pop(self.alias, None)` and close it if present. Consider moving the pool reset out of `ensure_timezone()`.

**8. Repeated `if self.pool` branching (possible Repeated Switches)**
- **Location:** `django/db/backends/postgresql/base.py:244, 345, 391, 404, 502`
- **Quoted:** `if self.pool:` and `if self.connection is not None and not self.pool:`
- **Why it matters:** opening, closing, configuring and health-checking a connection each re-decide between pooled and direct. A new lifecycle hook must remember to do the same.
- **Fix:** acceptable at this size. If it grows, put acquire, release and configure behind one small strategy object.

**9. Reaching into psycopg's private `_pool` (possible Message Chains)**
- **Location:** `django/db/backends/postgresql/base.py:392-395`
  ```python
  # Ensure the correct pool is returned. This is a workaround
  # for tests so a pool can be changed on setting changes
  # (e.g. USE_TZ, TIME_ZONE).
  self.connection._pool.putconn(self.connection)
  ```
- **Why it matters:** production code depends on a third-party private attribute, and the comment says it's there for tests.
- **Fix:** store the originating pool on the wrapper in `get_new_connection()` and call `putconn()` on that.

**10. Repeated pool setup in tests (possible Duplicated Code)**
- **Location:** `tests/backends/postgresql/tests.py:279-280, 289/300, 313-314, 330-331, 341-342`
  ```python
  new_connection = no_pool_connection(alias="default_pool")
  new_connection.settings_dict["OPTIONS"]["pool"] = True
  ```
- **Why it matters:** the tests call a helper named `no_pool_connection` and then turn the pool on, which obscures the intent. Separately, the local `connections = []` at line 248 shadows the module's `connections` import.
- **Fix:** add a helper such as `pool_connection(options=True)`, and rename the local list to `opened_connections`.

**11. Commit scope and message**
- **Location:** commit `fad334e1a9`; example hunk at `django/db/backends/base/base.py:274-277`
- **Standard:** `docs/internals/contributing/committing-code.txt`: "if implementing feature X requires a small change to library Y, first commit the change to library Y", and "In the body of the commit message more detail is better than less."
- **Why it matters:** the new `ProgrammingError` guard in the shared `BaseDatabaseWrapper.ensure_connection()` ships inside a PostgreSQL feature commit. The message body has only co-author lines, and the guard's only direct test is PostgreSQL and psycopg 3 specific.
- **Fix:** split the base-class guard into a preparatory commit, or at least explain it in the message body.

## Spec

No spec available. The packet gives only a PR title and a link to ticket #33497, with no issue text or PR description, and the checkout has no matching spec file. The Spec reader was skipped, so this review does not say whether the change does what the ticket asked for.

## Summary

Standards: 11 findings (3 hard violations, 8 judgement calls); the worst is the docs saying `"pool"` is ignored with `psycopg2` when the code raises `ImproperlyConfigured` (finding 4). Spec: not reviewed, no spec available.
