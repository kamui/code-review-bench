# Thermo-nuclear review: `9b22457987..2396933ca9` (Ticket #34384)

For the default user model, the fix works: a session hashed under a key in `SECRET_KEY_FALLBACKS` is accepted and re-hashed with the current `SECRET_KEY`. There are three problems, the first of which is a crash that should be fixed before merge.

## P1: Custom users with their own `get_session_auth_hash()` now raise `AttributeError` instead of being logged out

**Location:** `django/contrib/auth/__init__.py:213-216`

`get_user()` still enters this block for any user that passes `hasattr(user, "get_session_auth_hash")`. On a hash mismatch it now calls `user.get_session_auth_fallback_hash()` without checking that the method exists. Only `AbstractBaseUser` defines it.

`docs/topics/auth/default.txt` ("Session invalidation on password change") explicitly supports a user model that either inherits from `AbstractBaseUser` or implements its own `get_session_auth_hash()`. A model or backend user object of the second kind breaks as soon as a session holds a non-empty, stale hash. An ordinary password change made on another device is enough.

No key rotation is needed. The first iterable of the generator expression is evaluated immediately, so the call happens even when `SECRET_KEY_FALLBACKS = []`.

I confirmed this with a plain user class returned by a custom backend. Both `SECRET_KEY_FALLBACKS=[]` and `["old"]` gave `AttributeError: 'PlainUser' object has no attribute 'get_session_auth_fallback_hash'`. The session was not flushed, so each later request that evaluates `request.user` with that session fails the same way. Before this change the session was flushed and the request continued as `AnonymousUser`.

**Fix direction:** treat a missing fallback method as "no fallback hashes" and flush as before. Add a test with a user object that does not inherit from `AbstractBaseUser`.

## P2: The fallback hashes ignore an overridden `get_session_auth_hash()`

**Location:** `django/contrib/auth/base_user.py:141-143`, used at `django/contrib/auth/__init__.py:213-216`

`get_session_auth_fallback_hash()` calls the private `_get_session_auth_hash()`, which always computes the default password-only HMAC. It does not follow a subclass's override of `get_session_auth_hash()`, for example one that also mixes in the email or a revocation counter. Nothing in the added docs tells override authors to override the fallback method too.

This has two consequences, both confirmed by patching `User.get_session_auth_hash` to hash `password + email`:

- **The ticket's bug remains for these projects.** A session created with the override, followed by a key rotation with the old key in the fallbacks, returned `AnonymousUser`. The stored override hash can never equal the password-only fallback.
- **The override's invalidation can be bypassed.** A session holding the default password-only hash, checked after the override was in place and during a rotation, was accepted. It was then upgraded to the new hash. So a session that the override should reject is kept alive. This applies when stored sessions carry the default hash, either because they predate the override or because the override sometimes delegates to `super()`.

**Fix direction:** have the fallback path compute the same function as `get_session_auth_hash()` with a different secret. Alternatively, don't apply the inherited fallback when `get_session_auth_hash` is overridden, and document that overriders must supply a matching fallback method.

## P3: Rotating the session key during `get_user()` can still log users out on their first requests after a rotation

**Location:** `django/contrib/auth/__init__.py:217`

`cycle_key()` now runs while lazily loading `request.user`, which can be on any ordinary GET. It deletes the old session row before the browser has received the new cookie.

With the database backend, take two parallel requests carrying the old cookie. Request A upgrades and deletes the old key. If request B loads the session after that, it gets an empty session and `AnonymousUser`. I confirmed this with two `SessionStore` objects on the same key: A returned the user, while B returned `AnonymousUser` with `session.is_empty()` true. `SessionMiddleware.process_response` answers an empty session that arrived with a cookie by calling `delete_cookie`. If B's response reaches the browser after A's, it removes the new cookie.

By code reading (not run), a 5xx response on the upgrading request has a similar result. `SessionMiddleware` skips saving and `Set-Cookie` for 5xx, but the old key is already gone.

These users were also logged out before this change, so this is a gap in the fix, not a new regression.

**Fix direction:** consider updating only `HASH_SESSION_KEY` and keeping the session key. If rotating the key is a deliberate security choice, this race is the cost of it.

## Checks run

`auth_tests`, `sessions_tests` and a scratch probe module (kept outside the clone) ran together under `test_sqlite`: 988 tests, OK, with 12 skipped and 1 expected failure. The probes print their outcomes rather than asserting them, so the behaviour described above comes from that printed output, not from the pass result.

I found no devex or feature-gate problems in the diff.
