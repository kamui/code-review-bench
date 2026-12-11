# Thermo Nuclear Review — `django/django#16631`

Commit under review: `2396933ca99c6bfb53bda9e53968760316646e01` (`main...review-head`) — *"Fixed #34384 -- Fixed session validation when rotation secret keys."*

## Actionable Findings

### 1. Unguarded `user.get_session_auth_fallback_hash()` breaks custom user models that do not inherit from `AbstractBaseUser`

- **Priority:** High
- **Location:** `django/contrib/auth/__init__.py` lines 213-216
- **Evidence traced:**
  - `get_user()` guards the primary session hash check at `django/contrib/auth/__init__.py:200` with `if hasattr(user, "get_session_auth_hash"):` (consistent with `login()` at line 103 and `update_session_auth_hash()` at line 243).
  - Django explicitly documents that custom user models do not have to subclass `AbstractBaseUser` to participate in session hash verification (`docs/topics/auth/default.txt:920-923`: *"If your `AUTH_USER_MODEL` inherits from `AbstractBaseUser` or implements its own `get_session_auth_hash()` method, authenticated sessions will include the hash returned by this function."*).
  - When `session_hash` is truthy and does not match `user.get_session_auth_hash()` (for instance, after a password change, session invalidation, or a stale/tampered `_auth_user_hash`), lines 213-216 unconditionally call `user.get_session_auth_fallback_hash()` without checking `hasattr(user, "get_session_auth_fallback_hash")`. Notably, this happens even when `settings.SECRET_KEY_FALLBACKS` is empty (contrary to the new documentation in `docs/ref/contrib/auth.txt:698-701`, which states fallback verification runs when `SECRET_KEY_FALLBACKS` are provided).
- **Failure / break:**
  - For any custom user model that implements `get_session_auth_hash()` without inheriting from `AbstractBaseUser`, every invalidated or mismatched session hash raises an unhandled `AttributeError: '<UserModel>' object has no attribute 'get_session_auth_fallback_hash'` (HTTP 500) instead of flushing the session and returning `AnonymousUser()`.
  - Because the exception is raised before `request.session.flush()` (line 220), the stale session is never cleared; affected users remain trapped in a persistent HTTP 500 error loop on every subsequent request that accesses `request.user` until they manually delete their session cookie or the session expires.
  - Introducing an unguarded requirement for a new method in a bugfix release (`4.1.8`) is a backwards-incompatible breaking change. Guarding the fallback check with `hasattr(user, "get_session_auth_fallback_hash")` (and optionally skipping it when `settings.SECRET_KEY_FALLBACKS` is empty) resolves the breakage.

### 2. Calling `request.session.cycle_key()` inside `get_user()` deletes the active session key mid-request, causing concurrent-request logouts, `SessionInterrupted` 500s, and session loss on 5xx responses

- **Priority:** High
- **Location:** `django/contrib/auth/__init__.py` lines 217-218
- **Evidence traced:**
  - When a session validates against a fallback secret in `get_user(request)`, lines 217-218 run:
    ```python
    request.session.cycle_key()
    request.session[HASH_SESSION_KEY] = session_auth_hash
    ```
  - On all server-side session backends (`db`, `cache`, `cached_db`, `file`), `SessionBase.cycle_key()` (`django/contrib/sessions/backends/base.py:298-307`) immediately generates a new key `K2`, persists `self._session` to storage under `K2` (note: at line 217 `self._session` still contains the *old* fallback `HASH_SESSION_KEY` because line 218 has not executed yet), and immediately calls `self.delete(K1)` to remove the old session key from the database, cache, or filesystem.
  - The updated `HASH_SESSION_KEY` is only saved to storage and the new `sessionid=K2` cookie is only sent to the browser later in `SessionMiddleware.process_response()` (`django/contrib/sessions/middleware.py:47-76`), and only when `response.status_code < 500` (line 57).
  - The new test `tests/auth_tests/test_basic.py:143-164` hides the persistence and ordering issue because it reuses the same in-memory `request.session` object for the second `get_user(request)` call without saving or reloading from the session store.
- **Failure / break:**
  - **Concurrent requests after key rotation:** Unlike `login()` or `update_session_auth_hash()`, `get_user()` executes lazily on every authenticated request (including parallel page subrequests, XHR/fetch/API calls, and multiple open tabs). Immediately after rotating `SECRET_KEY` with `SECRET_KEY_FALLBACKS`, the first request to access `request.user` deletes `K1` in storage before the browser receives `Set-Cookie: sessionid=K2`. Any concurrent request carrying `sessionid=K1` that loads the session after `self.delete(K1)` receives `{}` and authenticates as `AnonymousUser()` (causing spurious 401/403 errors or login redirects, and logging the user out if that response writes to a fresh session and wins the cookie race). Any concurrent request that had already loaded `K1` before deletion and modifies the session hits `UpdateError` in `SessionMiddleware.process_response()` (`django/contrib/sessions/middleware.py:59-65`) and fails with HTTP 500 `SessionInterrupted`.
  - **Permanent logout on 5xx or aborted responses:** If a view raises an unhandled exception (5xx) after accessing `request.user`, or the client disconnects before receiving response headers, `SessionMiddleware.process_response()` skips `request.session.save()` and `response.set_cookie()`. Because `K1` was already deleted during `get_user()` (and is never rolled back on `cache`/`file`/`cached_db`, or on `db` under the default `ATOMIC_REQUESTS=False`), the client's existing cookie `K1` now refers to a deleted session—permanently logging the user out and destroying all session data.
  - **Non-`SessionMiddleware` callers:** Any caller invoking `get_user(request)` without a subsequent HTTP `SessionMiddleware.process_response()` setting a new cookie (such as ASGI WebSocket consumers or custom auth checks) deletes `K1` in storage without updating the client's cookie, invalidating the user's active browser session (while persisting `K2` with the stale fallback `HASH_SESSION_KEY`).
  - Removing `request.session.cycle_key()` and only executing `request.session[HASH_SESSION_KEY] = session_auth_hash` sets `request.session.modified = True`, which causes `SessionMiddleware.process_response()` to re-encode and save the session (or re-sign the cookie for `signed_cookies`) using the new `SECRET_KEY` and new `HASH_SESSION_KEY` without deleting `K1`.

### 3. `login()` still flushes an existing authenticated user's session when re-logging in with a fallback-signed `HASH_SESSION_KEY`

- **Priority:** Low
- **Location:** `django/contrib/auth/__init__.py` lines 106-116
- **Evidence traced:**
  - `login()` is the only other place in Django that validates `request.session.get(HASH_SESSION_KEY)` against `user.get_session_auth_hash()`:
    ```python
    if SESSION_KEY in request.session:
        if _get_user_session_key(request) != user.pk or (
            session_auth_hash
            and not constant_time_compare(
                request.session.get(HASH_SESSION_KEY, ""), session_auth_hash
            )
        ):
            request.session.flush()
    ```
  - In `LoginView` (`django/contrib/auth/views.py:73,79-108`), `redirect_authenticated_user` defaults to `False`, so a POST to `LoginView` calls `auth_login(self.request, form.get_user())` without first evaluating `request.user` (and thus without running `get_user()`).
  - This PR updates `get_user()` to verify fallback hashes via `get_session_auth_fallback_hash()`, but does not apply fallback verification to `login()`.
- **Failure / break:**
  - If an already-authenticated user submits a login form after `SECRET_KEY` rotation (before any request has triggered `get_user()` to migrate `HASH_SESSION_KEY`), `constant_time_compare()` against the new `session_auth_hash` returns `False` and `login()` calls `request.session.flush()`, silently wiping the user's existing session data instead of preserving it as expected when the same user re-authenticates without a password change (`tests/auth_tests/test_views.py:851-853`).
