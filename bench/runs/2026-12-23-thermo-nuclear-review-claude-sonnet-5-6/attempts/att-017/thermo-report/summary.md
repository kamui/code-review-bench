# Thermo Nuclear Review: django/django#16631

Range: `9b224579875e30203d079cc2fee83b116d98eb78..2396933ca99c6bfb53bda9e53968760316646e01`

The change does what it intends for the stock `AbstractBaseUser` hash. It has two problems with user classes that customize session hashing, which the stock-user test does not cover.

## Findings

### P2: Custom user classes that implement only `get_session_auth_hash()` now raise `AttributeError` instead of being logged out

**Location:** `django/contrib/auth/__init__.py:213-215` (the gate is at line 200)

`get_user()` still decides whether to verify a session with `hasattr(user, "get_session_auth_hash")`. Once the current-key comparison fails, it now also calls `user.get_session_auth_fallback_hash()`, which only `AbstractBaseUser` provides. A user class that does not inherit from `AbstractBaseUser` but implements its own `get_session_auth_hash()` passes the gate and crashes on that call. `docs/topics/auth/default.txt` ("Session invalidation on password change") names this as a supported setup: the model "inherits from `AbstractBaseUser` or implements its own `get_session_auth_hash()` method".

The crash does not require key rotation. The first iterable of a generator expression is evaluated immediately, so the method is looked up even when `SECRET_KEY_FALLBACKS` is empty. Any non-empty stale hash triggers it, for example another browser's session after a password change.

**Break:** at the base revision that session was flushed and the request continued as `AnonymousUser`. At head, `get_user()` raises `AttributeError` before reaching `flush()`, so the bad session stays stored and the next request fails the same way. I reproduced this with a plain user class, a custom backend and `SECRET_KEY_FALLBACKS=[]`: two consecutive calls both raised `'DuckUser' object has no attribute 'get_session_auth_fallback_hash'`, and the session still existed afterwards. Since this is headed for a 4.1.8 patch release, affected projects would get it on a routine upgrade.

**Suggested direction:** treat the fallback method as optional (no fallback hashes if it is absent), so that such users still reach `flush()`.

### P2: Fallback hashes ignore an overridden `get_session_auth_hash()`

**Location:** `django/contrib/auth/base_user.py:141-143`, consumed at `django/contrib/auth/__init__.py:213-218`

`get_session_auth_fallback_hash()` calls the private `_get_session_auth_hash(secret=...)`, which always computes the stock password-only HMAC. It does not go through `get_session_auth_hash()`, which is a documented method that subclasses can override (for example, to mix in a per-user revocation nonce). The new verification therefore compares against a different algorithm from the one that created the session. The new docs do not tell anyone who overrides the hash to override the fallback method too.

This has two consequences, both reproduced by patching `User.get_session_auth_hash`:

1. **The fix does not apply to overrides.** With an override that uses its own salt and input, a session created under `SECRET_KEY="old"` returned `AnonymousUser` under `SECRET_KEY="new", SECRET_KEY_FALLBACKS=["old"]`. Those projects are still logged out on rotation, which is the bug in #34384.
2. **A revoked session can be accepted.** Take an override that returns the stock hash by default and a nonce-based hash once a user's sessions are revoked. A session created under the old key, then revoked, was accepted during rotation because its stored value matches the stock fallback hash. Line 218 then rewrote it with the *current* overridden hash, so the next request accepted it too. It stays valid even after the fallback key is removed, since it now matches the current hash. At the base revision the session was flushed.

The second case needs that particular delegating override, plus a revocation while old-key sessions are still live. The first affects any override whose output differs from the stock hash.

**Suggested direction:** derive the fallback hashes from the same overridable computation as the current hash, or explicitly require (and document) that overriding one means overriding both. In the latter case, the stock fallback should not apply to a subclass that overrides only `get_session_auth_hash()`.

## Checked, with no finding

- **Password changes** still invalidate stock sessions, because fallback hashes are computed from the current `self.password`.
- **Missing or empty session hash** flushes as before. `session_auth_hash` is not read while unbound, because `session_hash and any(...)` short-circuits.
- **`None` in `SECRET_KEY_FALLBACKS`** makes `salted_hmac()` use the current key, so it does not widen what is accepted.
- **Parallel requests during rotation** (not counted as a finding): `cycle_key()` deletes the old session, so a second request still carrying the old cookie resolves to `AnonymousUser` with an empty session. I reproduced this at the `get_user()` level. From reading `SessionMiddleware`, that response would also delete the cookie. The base revision logged out every such session anyway, so this is a remaining limit of the fix, not a regression.
- **Secrets, environment variables, dependencies and feature gates:** the diff changes none.

## Verification

- `auth_tests sessions_tests` with `test_sqlite`: 984 tests ran, OK (12 skipped, 1 expected failure).
- Four temporary probe tests, kept outside the clone, produced the behavior described above. They call `get_user()` directly rather than going through the full middleware stack.
- The clone was not modified.
