# Thermo Nuclear Review — `django/django#16631`

Audited range: `9b224579875e30203d079cc2fee83b116d98eb78..2396933ca99c6bfb53bda9e53968760316646e01` (`main...review-head`) — *"Fixed #34384 -- Fixed session validation when rotation secret keys."*

## Findings

### 1. Unconditional call to `user.get_session_auth_fallback_hash()` crashes custom user models that do not inherit from `AbstractBaseUser`

- **Priority:** High
- **File:** `django/contrib/auth/__init__.py` (lines 200–221)
- **Evidence:**
  - `django/contrib/auth/__init__.py:200` guards session hash verification with `if hasattr(user, "get_session_auth_hash"):` (consistent with `login()` at lines 103–104 and `update_session_auth_hash()` at lines 243–244), because Django explicitly supports custom user models that implement `get_session_auth_hash()` without subclassing `AbstractBaseUser` (`docs/topics/auth/default.txt:920-923`), as well as custom authentication backends returning non-`AbstractBaseUser` user objects.
  - When `session_hash` is present (truthy) and fails `constant_time_compare(session_hash, session_auth_hash)` (lines 205–208), lines 213–216 unconditionally execute:
    ```python
    if session_hash and any(
        constant_time_compare(session_hash, fallback_auth_hash)
        for fallback_auth_hash in user.get_session_auth_fallback_hash()
    ):
    ```
  - There is no `hasattr(user, "get_session_auth_fallback_hash")` check, nor any short-circuit when `settings.SECRET_KEY_FALLBACKS` is empty (contrary to `docs/ref/contrib/auth.txt:698-701`, which states fallback verification runs *"if the verification fails and `SECRET_KEY_FALLBACKS` are provided"*).
- **Failure / Breakage:**
  - Any custom user model or custom-backend user object that implements `get_session_auth_hash()` without inheriting from `AbstractBaseUser` (and without implementing the newly introduced `get_session_auth_fallback_hash()`) raises an unhandled `AttributeError: '<User>' object has no attribute 'get_session_auth_fallback_hash'` whenever a session hash does not match — including on normal password changes, even when `SECRET_KEY_FALLBACKS` is at its default empty value (`[]`).
  - Because the `AttributeError` aborts `get_user()` before reaching `request.session.flush()` on line 220, the invalidated session is never cleared from storage or cookies. Every subsequent request carrying that session cookie fails with HTTP 500 whenever `request.user` (or `request.auser()`) is evaluated, leaving the user permanently stuck on 500 errors until they manually delete their session cookie.
  - Guarding the fallback check with `hasattr(user, "get_session_auth_fallback_hash")` (e.g., `if session_hash and hasattr(user, "get_session_auth_fallback_hash") and any(...)`) preserves backwards compatibility and falls through cleanly to `request.session.flush(); user = None`.

### 2. Calling `request.session.cycle_key()` inside `get_user()` breaks concurrent requests, 5xx/streaming responses, and non-middleware callers during secret rotation

- **Priority:** High
- **File:** `django/contrib/auth/__init__.py` (lines 217–218)
- **Evidence:**
  - When a session validates against a fallback secret in `get_user(request)`, lines 217–218 run:
    ```python
    request.session.cycle_key()
    request.session[HASH_SESSION_KEY] = session_auth_hash
    ```
  - On all server-side session backends (`db`, `cache`, `cached_db`, and `file`), `SessionBase.cycle_key()` (`django/contrib/sessions/backends/base.py:298-308`) immediately calls `self.create()` — persisting a new session key (`KEY_NEW`) containing the current `_session_cache` (which still holds the old `HASH_SESSION_KEY`, since line 218 has not run yet) — and then immediately calls `self.delete(key)`, deleting `KEY_OLD` from persistent storage *during* `get_user(request)`, before the view completes or `SessionMiddleware.process_response` sends a `Set-Cookie` header.
  - On `signed_cookies` (`django/contrib/sessions/backends/signed_cookies.py:60-65`), `cycle_key()` calls `self.save()`, redundantly compressing and signing the session with the stale `HASH_SESSION_KEY` immediately before line 218 mutates `HASH_SESSION_KEY` and marks `modified = True` for `SessionMiddleware.process_response` to re-sign again.
  - Meanwhile, simply executing `request.session[HASH_SESSION_KEY] = session_auth_hash` (without `cycle_key()`) already sets `request.session.modified = True`, causing `SessionMiddleware.process_response` (`django/contrib/sessions/middleware.py:47-76`) to call `request.session.save()` and re-encode/re-sign the session data with the new `SECRET_KEY` on `db`, `file`, and `cached_db`, update the dict on `cache`, and re-sign and send the updated cookie on `signed_cookies`.
  - The added test `tests/auth_tests/test_basic.py:143-164` masks the immediate-deletion persistence side effects because it reuses the same in-memory `request` object across both `get_user(request)` calls rather than exercising `SessionMiddleware` or concurrent/reloaded sessions, while explicitly asserting `self.assertNotEqual(request.session.session_key, prev_session_key)`.
- **Failure / Breakage:**
  - **Concurrent requests race condition (401/403, forced logout via cookie deletion, or `SessionInterrupted` 500):** Immediately after `SECRET_KEY` rotation, whenever a logged-in user's browser issues concurrent requests carrying `Cookie: sessionid=KEY_OLD` (e.g., parallel XHR/fetch/API calls, page plus authenticated sub-resources, multiple tabs, HTMX, or async requests), Request 1 calls `get_user()` -> `cycle_key()` and immediately deletes `KEY_OLD` from storage.
    - If concurrent Request 2 loads `KEY_OLD` after deletion, `SessionStore.load()` returns `{}` with `_session_key = None`, so Request 2 treats the user as `AnonymousUser()` (failing with 401/403/login redirect, or CSRF 403 when `CSRF_USE_SESSIONS = True`). Worse, in `SessionMiddleware.process_response` (`django/contrib/sessions/middleware.py:36-42`), `settings.SESSION_COOKIE_NAME in request.COOKIES and empty` evaluates to `True`, so Request 2 responds with `response.delete_cookie(settings.SESSION_COOKIE_NAME)`. If Request 2's response is processed after Request 1's `Set-Cookie: sessionid=KEY_NEW`, the browser deletes the new session cookie and **permanently logs the user out** — directly defeating the purpose of this PR.
    - If concurrent Request 2 loaded `KEY_OLD` before Request 1 deleted it and modifies the session without invoking `get_user()`, Request 2's `SessionMiddleware.process_response` calls `request.session.save()` on the deleted key, raising `UpdateError` -> `SessionInterrupted` (HTTP 500, `django/contrib/sessions/middleware.py:59-65`).
  - **5xx errors, aborted responses, and `StreamingHttpResponse` permanently log users out:** `SessionMiddleware.process_response` skips `request.session.save()` and `response.set_cookie(...)` for 5xx responses (`django/contrib/sessions/middleware.py:57-76`), and has already emitted response headers before a `StreamingHttpResponse` generator runs. Because `cycle_key()` already deleted `KEY_OLD` from storage during `get_user()` (immediately committed for `cache`, `cached_db`, `file`, and for `db` under the default `ATOMIC_REQUESTS = False` or when `request.user` is accessed in middleware before a view's atomic block), the client never receives `KEY_NEW` while `KEY_OLD` is already gone, logging the user out on the next request and stranding `KEY_NEW` (still containing the stale fallback hash) in storage.
  - **Direct callers of `get_user(request)` outside `SessionMiddleware` destroy sessions:** Any caller invoking `django.contrib.auth.get_user(request)` without subsequently calling `request.session.save()` and returning a `Set-Cookie` header (e.g., ASGI/WebSocket authentication middleware or custom tooling) causes `get_user()` to delete the user's persisted `KEY_OLD` from storage and move it to an uncommunicated `KEY_NEW`, logging the user out.
  - Removing `request.session.cycle_key()` and only updating `request.session[HASH_SESSION_KEY] = session_auth_hash` avoids all of these failure modes while still migrating sessions to the new `SECRET_KEY` on the response save.

### 3. `login()` still compares `HASH_SESSION_KEY` only against the current `SECRET_KEY`, flushing existing session data on same-user re-login during secret rotation

- **Priority:** Low
- **File:** `django/contrib/auth/__init__.py` (lines 106–116)
- **Evidence:**
  - This PR updates `get_user()` in `django/contrib/auth/__init__.py` to validate `HASH_SESSION_KEY` against `SECRET_KEY_FALLBACKS`, but leaves the sibling `HASH_SESSION_KEY` check in `login()` in the same file unchanged (`django/contrib/auth/__init__.py:106-116`):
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
  - Django explicitly expects re-logging in as the same user without a password change to preserve the existing session rather than flushing it (`tests/auth_tests/test_views.py:851-853`).
  - `LoginView` has `redirect_authenticated_user = False` by default (`django/contrib/auth/views.py:73,80`), so a POST directly to a login view (or any custom re-authentication view that does not evaluate `request.user` prior to calling `login(request, user)`) reaches `login()` while `request.session[HASH_SESSION_KEY]` still holds the fallback-secret hash.
- **Failure / Breakage:**
  - When an already-authenticated user submits a re-login request after `SECRET_KEY` rotation (with the previous key in `SECRET_KEY_FALLBACKS`) before any request has upgraded `HASH_SESSION_KEY` via `get_user()`, `constant_time_compare` returns `False` and `login()` executes `request.session.flush()`, unexpectedly discarding all other data stored in that user's session (such as shopping cart contents, messages, or multi-step form state).
