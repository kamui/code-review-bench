## Review: django/django#16631 — Session validation during secret key rotation

### Verdict

**Request changes.** The fix preserves sessions for Django’s built-in user model during key rotation. Before merging, preserve the existing logout behavior for custom users that implement only the original session hash method.

### Findings

`django/contrib/auth/__init__.py:213–215` **Preserve session invalidation for custom users.** `docs/topics/auth/default.txt:920–927` supports models that implement `get_session_auth_hash()` without inheriting `AbstractBaseUser`. After a password change, a nonempty stale hash reaches `user.get_session_auth_fallback_hash()` even with `SECRET_KEY_FALLBACKS=[]`. For a model with only the original hook, this raises `AttributeError` when middleware resolves `request.user`. The base revision flushed the session and returned `AnonymousUser`. Check for the fallback method separately and treat its absence as no match. Add a regression test that verifies both the flush and the anonymous result for such a user.

**Optional:** `tests/auth_tests/test_basic.py:151–164` **Exercise unsuccessful fallback comparisons.** The new test supplies one matching key, and `test_changed_password_invalidates_session` runs with no fallbacks. Neither checks that a stale password hash is rejected while the old signing key is still trusted. Change the password after login, retain the old key during rotation, and assert that `get_user()` returns `AnonymousUser` and clears the session. Put an unrelated key first in the success case to cover a later match.

**Optional:** `docs/topics/auth/customizing.txt:725–730` **Explain how custom session hashes participate in rotation.** The inherited fallback method calls `_get_session_auth_hash()` directly. A subclass that includes extra state in `get_session_auth_hash()` will still lose those sessions during rotation because the default fallback hashes only the password. Document that custom hash implementations should provide `get_session_auth_fallback_hash()` using the same inputs for each fallback key.

### Five-axis assessment

- **Correctness** — The patch fixes the pre-existing logout on key rotation for the default user. The missing-method exception is a regression.
- **Readability** — The code distinguishes a missing hash from a mismatch and explains when it tries fallback keys.
- **Architecture** — The user model computes hashes and `get_user()` manages the session. The new model method needs an independent guard at that boundary.
- **Security** — The default implementation uses constant-time comparisons, cycles the session key on a fallback match, and stores the current hash. Missing or unmatched hashes still trigger a flush.
- **Performance** — A current-key match does no fallback work. The generator stops at the first match and adds no database query per key.

### Verification

- Reviewed `main...review-head` from `9b224579875e30203d079cc2fee83b116d98eb78` to `2396933ca99c6bfb53bda9e53968760316646e01`. Confirmed a clean `review-head` at that SHA before and after testing. `git diff --check` passed.
- Two overlapping SQLite selections finished successfully. The auth suite excluding `test_auser` ran 606 tests with 10 skips. The focused auth, signing, and session run included the new regression test and ran 414 tests with 2 skips and 1 expected failure.
- Two runs including `TestAuthenticationMiddleware.test_auser` timed out after five minutes each. That test also timed out in isolation after 25 seconds. Its cause remains unverified.
- I traced the custom-user regression in source. The read-only policy did not authorize testing a disposable copy, so I skipped the condition inversion experiment. The packet supplied no build or manual verification results, and I did not run a build.
