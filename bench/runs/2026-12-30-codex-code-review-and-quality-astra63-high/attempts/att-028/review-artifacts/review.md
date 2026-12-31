## Review: Django #16631 — Session validation during secret key rotation

### Context

The PR fixes #34384 for Django’s default user model. A matching fallback keeps the user signed in, cycles the session key, and replaces the stored authentication hash. The two custom-model regressions below are new in this change.

### Findings

**Critical:** `django/contrib/auth/base_user.py:141–149` — **Preserve custom session revocation rules during rotation.** The inherited fallback method hashes only `self.password`, bypassing overrides of `get_session_auth_hash()`. For example, a model may use the default hash until a user enables two-factor authentication, then include that state to invalidate prior sessions. If the previous secret is still configured, the old password-only hash can match a fallback. `get_user()` then upgrades the stale session to the current custom hash. The base code rejected that mismatch. Use the default fallback only for the default hash implementation. Let models with custom hashes opt in with matching fallback logic, document that contract, and test that changing custom state still invalidates the session during rotation.

`django/contrib/auth/__init__.py:213–215` — **Keep the new fallback method optional for existing user models.** `docs/topics/auth/default.txt:920–927` supports models that implement `get_session_auth_hash()` without inheriting `AbstractBaseUser`. After a password change, a nonempty stale hash now triggers `AttributeError` on the missing method, even with `SECRET_KEY_FALLBACKS=[]`. Previously Django flushed the session and returned `AnonymousUser`. Check for the fallback method before calling it. If absent, follow the existing rejection path. Test a model with only the original method, both with and without fallback keys.

**Optional:** `tests/auth_tests/test_basic.py:151–158` — **Exercise fallback rejection and ordering.** The new test supplies one matching key. The existing password-change test in `test_middleware.py` uses no fallbacks, so neither case verifies rejection when the fallback list is nonempty. Include an unrelated key before the valid one and add a case where the password changes before rotation. Assert that the latter returns `AnonymousUser` and flushes the session.

**Optional:** `tests/auth_tests/test_basic.py:159–164` — **Verify the upgraded session on a fresh request.** Both calls read the same in-memory session. The second assertion can pass even if the browser never receives a usable replacement cookie. Make two client requests through `SessionMiddleware`, removing the fallback before the second request, and check that the same user remains authenticated.

### Five-axis assessment

- **Correctness** — Default users retain valid sessions across rotation. A missing hash or exhausted fallback list still causes a flush for these users.
- **Readability** — The comment explains why a failed comparison leads to another check.
- **Architecture** — The shared HMAC helper avoids duplication, but the new method assumes all user models share the same hash contract.
- **Security** — Comparisons use `constant_time_compare()`. The inherited fallback can override a custom decision to revoke a session.
- **Performance** — A current-key match skips fallback work. The generator stops at the first match and adds no per-key database queries.

### Verification

- Verified clean `review-head` at `2396933ca99c6bfb53bda9e53968760316646e01` before and after testing. The merge base was `9b224579875e30203d079cc2fee83b116d98eb78`. `git diff --check main...review-head` passed.
- The focused SQLite run covering basic auth, backends, synchronous auth middleware, auth views, and sessions completed successfully. It ran 568 tests, including the new regression test, with 2 skips and 1 expected failure.
- Runs including `TestAuthenticationMiddleware.test_auser` timed out. It also timed out in isolation. The cause is unconfirmed.
- The packet supplied no build or manual test results. The offline policy allowed focused tests only. I skipped condition inversion because the checkout was read-only and testing a disposable copy was not authorized.

### Verdict

**Request changes** — Preserve custom session invalidation and compatibility with existing user models before merging.
