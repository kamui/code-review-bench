## Review: django/django#16631 — Session validation during secret key rotation

### Context

On `main`, `get_user()` flushed sessions whose authentication hash matched only a fallback key. The patch fixes that pre-existing bug for the default user. The first three findings below are regressions introduced by this change.

### Findings

**Critical:** `django/contrib/auth/__init__.py:217–218` **Keep concurrent logout effective during rotation.** Two requests can load the same database session before either verifies its old hash. If one logs out, the other can still call `cycle_key()` on its cached data. `SessionBase.cycle_key()` creates a new row before deleting the old one, and the database backend ignores an already deleted row. The later response can therefore set a fresh authenticated cookie after logout. This bypasses the deleted-session check covered by `tests/sessions_tests/tests.py:369–389`. For server-side sessions, update the hash through the existing guarded save or make rotation conditional on atomically consuming the live session. Cover a logout between session load and fallback verification.

**Critical:** `django/contrib/auth/base_user.py:141–143` **Respect custom session invalidation rules.** The inherited fallback calls `_get_session_auth_hash()` directly, bypassing an override of `get_session_auth_hash()`. For example, a subclass may use the default hash until a revocation marker is set, then include that marker. During rotation, an earlier session still matches the password-only fallback. `get_user()` then writes the new marked hash into that session, keeping it authenticated despite revocation. When the primary method is overridden, require an explicit matching fallback implementation before accepting old hashes. Document the paired hooks and test that a changed revocation marker invalidates an old-key session.

`django/contrib/auth/__init__.py:213–215` **Treat the new fallback method as optional.** `docs/topics/auth/default.txt:920–927` supports user models that implement `get_session_auth_hash()` without inheriting `AbstractBaseUser`. After a password change, a nonempty stale hash now triggers `AttributeError` on `get_session_auth_fallback_hash()` even with `SECRET_KEY_FALLBACKS=[]`. Previously Django flushed the session and returned `AnonymousUser`. Check for the fallback method before calling it and use the existing flush path when absent. Test a user implementing only the original method with both empty and populated fallback lists.

**Optional:** `tests/auth_tests/test_basic.py:151–164` **Exercise rotation across requests.** The test reuses the same in-memory session after removing the old key. It cannot catch a failure to persist the updated hash or return the replacement cookie. Use a fresh request with the cookie from `SessionMiddleware` after removing the fallback. Put a nonmatching key first to cover iteration past the first candidate.

### Five-axis assessment

- **Correctness** — The new test covers a matching fallback, key cycling, and reuse of the updated hash in memory. Custom user compatibility remains broken.
- **Readability** — The names and comment make the order of verification clear.
- **Architecture** — Hash generation stays on the user model, but the caller assumes every model implements the new hook.
- **Security** — Comparisons remain constant-time. Both logout and custom revocation must remain effective during rotation.
- **Performance** — Current-key matches skip fallback work. On a mismatch, the generator stops at the first match and does at most one additional HMAC per configured key.

### Verification

- Verified clean `review-head` at `2396933ca99c6bfb53bda9e53968760316646e01` before and after testing. The merge base was `main` at `9b224579875e30203d079cc2fee83b116d98eb78`. `git diff --check main...review-head` passed.
- The 616-test SQLite selection covering authentication and sessions completed with 2 skips, 1 expected failure, and no unexpected failures. The 617-test run timed out after five minutes. Its additional test, `TestAuthenticationMiddleware.test_auser`, also timed out alone after 35 seconds. The cause is unconfirmed.
- The findings come from source review. The packet supplied no author test or build results. No build or condition inversion was run. The checkout was read-only and the task did not authorize testing a modified disposable copy.

### Verdict

**Request changes** before merging. Address the three regressions and add coverage for each.
