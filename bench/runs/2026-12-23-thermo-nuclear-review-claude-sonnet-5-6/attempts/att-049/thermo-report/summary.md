# Thermo-nuclear review: django/django#16631 (`9b22457987..2396933ca9`)

The change does fix key rotation for users who keep the stock `AbstractBaseUser.get_session_auth_hash()`. It does not hold for custom user models, in two different ways (findings 1 and 2). Finding 3 is a lower-priority race.

## 1. [Medium] User models with only `get_session_auth_hash()` now crash on a hash mismatch

`django/contrib/auth/__init__.py:200-216`

The guard at line 200 checks only for `get_session_auth_hash`, but line 215 then calls `user.get_session_auth_fallback_hash()`, a method this PR adds to `AbstractBaseUser` alone. A user object that does not inherit from `AbstractBaseUser` and implements its own `get_session_auth_hash()` has no such attribute. This is a supported setup: `docs/topics/auth/default.txt` says a model that "inherits from `AbstractBaseUser` or implements its own `get_session_auth_hash()` method" gets session verification.

Any non-empty session hash that fails the current-key check reaches this line. An ordinary password change made from another device is enough. `SECRET_KEY_FALLBACKS` does not need to be set, because the outer iterable of a generator expression is evaluated as soon as the expression is created.

Before this PR the session was flushed and the request continued as anonymous. Now `get_user()` raises `AttributeError`. The exception occurs before `flush()`, so the stale session survives and every later request from that cookie that evaluates `request.user` fails again. `logout()` does not get the user out either: it evaluates the same lazy user before it reaches `request.session.flush()`.

A fix is to treat a missing `get_session_auth_fallback_hash` as "no fallbacks" and fall through to the flush, with a test that uses such a user object.

## 2. [Medium] The fallback check ignores an overridden `get_session_auth_hash()`

`django/contrib/auth/base_user.py:141-152`, used at `django/contrib/auth/__init__.py:213-218`

`get_session_auth_fallback_hash()` calls the private `_get_session_auth_hash()`, which always hashes only `self.password` with the stock salt. It never goes through the public `get_session_auth_hash()`. A subclass that overrides the public method, for example to mix in an email address or a session version, stores the overridden value in the session at login. That produces two problems.

First, the bug this PR targets remains for those projects. After a key rotation the current-key check fails, the fallback values are password-only hashes that cannot match, and the session is flushed. This happens even with the old key in `SECRET_KEY_FALLBACKS`, and also for overrides that build on `super().get_session_auth_hash()`. The release note says the invalidation is fixed, and nothing in the docs tells override authors that they must also override the fallback method.

Second, the fallback can accept a session that the override rejects. Suppose the override returns `super().get_session_auth_hash()` for normal users and a different value once a user's sessions are revoked. A revoked user whose stored hash is the stock hash under the old key fails the current check, then matches the password-only fallback. Line 218 writes the new overridden hash into that session, so it stays valid. The same applies to sessions created before an override was deployed, if the key is rotated at the same time. Both cases require the old key to still be listed in the fallbacks. Before this PR these sessions were flushed.

The fallback values need to come from the same algorithm as the primary hash. At minimum, the built-in fallback should yield nothing when `get_session_auth_hash` is overridden, and the docs should say to override both methods.

## 3. [Low] `cycle_key()` on fallback match can log out a user with concurrent requests

`django/contrib/auth/__init__.py:217-218`

On the first request after a rotation, `cycle_key()` deletes the old server-side session and issues a new key. Another request from the same browser may still carry the old cookie, for instance a parallel AJAX call sent before the first response arrived. With the database backend it loads an empty session. `SessionMiddleware.process_response` sees an empty session with a session cookie on the request, and sends a cookie deletion. If that response arrives after the first one, the browser drops the new cookie and the user is logged out.

This is limited to the first request after rotation for each session, and before this PR those users were logged out anyway. The session key does not depend on `SECRET_KEY`, so updating `HASH_SESSION_KEY` alone would upgrade the session without this race. Keeping the rotation is a defensible hardening choice, but it has this cost. I traced this through the session code and did not reproduce it.

## Checked and found sound

- A password change still invalidates other sessions, because the fallback hashes are computed from the new password.
- A session with a missing or empty hash is still flushed.
- `session_auth_hash` is always bound when the fallback branch uses it.
- Comparisons stay constant-time.
- I found no developer-workflow changes and no feature-gate concerns.

## Verification

I ran `auth_tests` with `test_sqlite`: 607 tests, OK, 10 skipped. The clone was still clean afterwards. The new test covers only the stock `User` model, so it exercises none of the findings above. Findings 1 and 2 come from tracing the code; I did not run a reproduction for them.
