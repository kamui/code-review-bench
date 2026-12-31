## Review of django/django#16631 — Session validation during secret key rotation

### Context

The pre-existing bug in #34384 logged users out when a site rotated `SECRET_KEY` even if the old key remained in `SECRET_KEY_FALLBACKS`. The patch fixes that for the default user model. Both required findings below are regressions for custom users.

### Findings

`django/contrib/auth/__init__.py:213–216` **Preserve support for users that implement only `get_session_auth_hash()`.** Django explicitly supports this contract in `docs/topics/auth/default.txt:920–927`. After a password change, a nonempty stale hash reaches the new method call even when `SECRET_KEY_FALLBACKS` is empty. A user without `get_session_auth_fallback_hash()` now raises `AttributeError` during `request.user` resolution. On `main`, Django flushed the session and returned `AnonymousUser`. Treat an absent fallback method as an empty set of candidates. Test that a stale session is flushed and the user becomes anonymous when the model implements only the original method.

`django/contrib/auth/base_user.py:141–143` **Honor custom session invalidation rules during rotation.** The inherited fallback generator calls the password-only helper even when a subclass overrides `get_session_auth_hash()`. For example, a model can return the default hash until a user resets all sessions, then include a reset marker. If the password is unchanged and the old key is still configured, the inherited method accepts the pre-reset hash. `get_user()` then writes the new custom hash into a session that `main` would have invalidated. Use the default fallback generator only when the primary method uses the default policy. Require subclasses with a custom primary method to opt in with a matching fallback method, document that contract, and test a session reset during rotation.

**Optional:** `tests/auth_tests/test_basic.py:155–164` **Verify the rotated session on a fresh request.** The second `get_user()` call reuses the same in-memory session. It confirms the assignment but cannot tell whether the client receives a usable cookie and the updated hash survives a reload. Make two client requests through session middleware, with `SECRET_KEY_FALLBACKS=[]` on the second, and assert that the same user remains authenticated.

### Five-axis assessment

- **Correctness** — A default user with a matching fallback keeps the session, receives a new session key, and gets the current hash. Missing hashes and unmatched default hashes still trigger a flush.
- **Readability** — The comment makes the order of verification clear.
- **Architecture** — Keeping hash generation on the model fits Django’s design. The new hook needs to remain optional and consistent with the model’s primary method.
- **Security** — Comparisons still use `constant_time_compare()`. Fallback verification must respect custom session resets.
- **Performance** — Current-key matches do no fallback work. The generator stops at the first match and adds no database queries per fallback key.

### Verification

- Verified a clean `review-head` at `2396933ca99c6bfb53bda9e53968760316646e01` before and after review. The merge base was `main` at `9b224579875e30203d079cc2fee83b116d98eb78`. `git diff --check main...review-head` passed.
- The focused SQLite run covered authentication and sessions, including the new regression test. It completed 627 tests with 2 skips, 1 expected failure, and no unexpected failures.
- Two selections including `TestAuthenticationMiddleware.test_auser` timed out after five minutes each. That test also timed out alone after 25 seconds. Async behavior remains unverified. The evidence does not establish that the PR caused the timeout.
- The execution policy limited verification to focused tests, so I did not run a build. I skipped condition inversion because the checkout was read-only and the task did not authorize testing a disposable copy.

### Verdict

**Request changes** — Resolve both custom user regressions before merging.
