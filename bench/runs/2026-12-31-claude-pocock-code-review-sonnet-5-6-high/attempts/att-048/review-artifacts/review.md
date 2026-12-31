## Standards

- **Session hash test repeated in `get_user`**: `django/contrib/auth/__init__.py:202-221`. Judgement call: possible Repeated Switches (a loose fit, since it is really a redundant condition).
  - Code: `if not session_hash: session_hash_verified = False` / `else: ...`, then `if session_hash and any(...)` inside `if not session_hash_verified:`.
  - Why it matters: the reader has to work out that `session_auth_hash`, bound only in the `else` branch, is always set when the fallback branch uses it.
  - Fix: flatten so `session_hash` is tested once, for example by computing `session_auth_hash` unconditionally (at the cost of one unneeded HMAC when there is no session hash), or by moving the verify-and-upgrade logic into a small helper with early returns.

- **Singular name for a method that yields several hashes**: `django/contrib/auth/base_user.py:141-143` and `docs/topics/auth/customizing.txt:725-730`. Judgement call: possible Mysterious Name.
  - Code: `def get_session_auth_fallback_hash(self): for fallback_secret in ...: yield ...`. The docs likewise say "Yields the HMAC of the password field".
  - Why it matters: a caller, or someone overriding it on a custom user model, could expect it to return one string like `get_session_auth_hash()` does.
  - Fix: use a plural name such as `get_session_auth_fallback_hashes()`. At minimum, document that it yields one HMAC for each entry in `SECRET_KEY_FALLBACKS`.

- **`get_user()` is not cross-referenced in the new method docs**: `docs/topics/auth/customizing.txt:730`. Judgement call.
  - Standard: `docs/internals/contributing/writing-documentation.txt`, "Guidelines for reStructuredText files": "the more semantic markup you can add the better".
  - Why it matters: the function has its own entry in `docs/ref/contrib/auth.txt`, but the plain literal doesn't link to it.
  - Fix: use ``:func:`~django.contrib.auth.get_user` ``.

- **Typo in the commit subject**: commit `2396933ca9`. Judgement call (nit).
  - Standard: `docs/internals/contributing/committing-code.txt`, on writing detailed, past-tense commit messages. It has no explicit spelling rule.
  - Why it matters: "when rotation secret keys" is garbled and would stay in history.
  - Fix: reword to "when rotating secret keys".

- **Note outside the Standards axis (correctness): custom user classes may hit `AttributeError`**: `django/contrib/auth/__init__.py:200` and `:215-218`. Judgement call; not a documented-standard breach or a baseline smell.
  - The guard is still `hasattr(user, "get_session_auth_hash")`, but the new branch also calls `user.get_session_auth_fallback_hash()`.
  - Why it matters: a custom user class that defines only the former, without subclassing `AbstractBaseUser`, would raise `AttributeError` on a non-empty, mismatched session hash, where it used to flush the session. This happens even when `SECRET_KEY_FALLBACKS` is empty.
  - Fix: guard the fallback call, or confirm that this contract change is intended.

No hard violations of the documented standards were found. This axis was a static review, so no tests were run.

## Spec

The only spec available was the PR title and commit message, "Fixed #34384 -- Fixed session validation when rotation secret keys." The text of ticket #34384 was not available. The existing `SECRET_KEY_FALLBACKS` and session documentation was used as supporting context.

- **`get_user()` crashes for user models that only implement `get_session_auth_hash()`**: `django/contrib/auth/__init__.py:213-216`. Category (c), implemented but wrong.
  - Spec: "Fixed session validation when rotation secret keys."
  - Problem: the code guards on `hasattr(user, "get_session_auth_hash")` but then calls `user.get_session_auth_fallback_hash()` unconditionally. `docs/topics/auth/default.txt` supports a model that "inherits from `AbstractBaseUser` or implements its own `get_session_auth_hash()` method".
  - Failure: for a model that does only the latter, any hash mismatch, such as a password changed on another device, now raises `AttributeError` (a 500) instead of flushing the session. It happens even with `SECRET_KEY_FALLBACKS = []`, so it affects projects that never rotate keys. The session isn't flushed, so later requests keep failing. Reproduced both with and without fallbacks.
  - Fix: check for the method first, for example `getattr(user, "get_session_auth_fallback_hash", None)`, and flush if it is missing. Add a test.

- **Overrides of `get_session_auth_hash()` are ignored by the fallback check**: `django/contrib/auth/base_user.py:141-153`. Categories (a), missing or partial, and (c).
  - Spec: "Fixed session validation when rotation secret keys."
  - Problem: the fallback hashes always use the default password-only formula through the private `_get_session_auth_hash()`, not whatever the subclass's override computes.
  - Failure (not fixed): an `AbstractBaseUser` subclass with a custom hash (for example password plus username) is still logged out on rotation. Reproduced: `AnonymousUser`.
  - Failure (wrongly accepted): a session holding the default hash under the old key is accepted even though an override now computes something else. It is then re-stamped with the override's hash. Without rotation, that mismatch would flush the session, so deploying an override to revoke sessions can be bypassed. Reproduced: the user stays logged in.
  - Fix: route overrides through a secret-aware hook, or skip the default fallback when `get_session_auth_hash` is overridden. At minimum, document that both methods must be overridden together; the new text in `docs/topics/auth/customizing.txt:725-730` doesn't say so.

- **`login()` still ignores fallback keys**: `django/contrib/auth/__init__.py:106-115`. Category (a).
  - Spec: "Fixed session validation when rotation secret keys."
  - Problem: `login()` also validates the stored hash, but only against the current key. `docs/ref/settings.txt` says to "move the previous value to the beginning of `SECRET_KEY_FALLBACKS`. Then remove the old values … when you are ready to expire the sessions".
  - Failure: the same user logs in again during rotation, before anything has evaluated `request.user` for that session. The session is flushed and its data is lost. Reproduced by calling `auth.login()` directly: a `cart` value was gone.
  - Fix: use the same current-then-fallback check in `login()`, keeping the data and re-stamping the hash.

- **Cycling the session key on upgrade can log the user out during concurrent requests**: `django/contrib/auth/__init__.py:217`. Categories (b), not asked for, and (c).
  - Spec: "Fixed session validation when rotation secret keys."
  - Problem: re-stamping the hash is needed, but `cycle_key()` wasn't asked for. It deletes the old session immediately, and the new docs don't mention it.
  - Failure: after a rotation, a second request still carrying the old cookie (a parallel AJAX call or another tab) is anonymous. `SessionMiddleware` then responds with a cookie deletion, which can remove the freshly issued cookie in the browser. With the database backend, the first request succeeded and the second returned `AnonymousUser` with `Set-Cookie: sessionid=""; max-age=0`. The browser's handling of the two responses was not simulated.
  - Fix: update `HASH_SESSION_KEY` without cycling the key. If cycling is a deliberate hardening choice, document it and its effect on in-flight requests.

- **The new test covers only the default happy path**: `tests/auth_tests/test_basic.py:143-164`. Category (a).
  - Spec: "Fixed session validation when rotation secret keys."
  - Missing cases: a non-matching fallback flushes the session; the matching key is not first in the fallback list; a user model has a custom `get_session_auth_hash()`, or has one without the fallback method.
  - Why it matters (persistence not proven): the second block reuses the same in-memory `request.session` and never saves or reloads it, so it doesn't show that the upgraded hash survives to a later request.
  - Fix: add those cases, and go through `self.client` requests (or `save()` and reload) for the upgrade check.

Checks run for this axis: `auth_tests.test_basic` passed (13 tests). The full `auth_tests` run was also started once, but its output was cut off before the summary line, so its result is unknown. A scratch reproduction script outside the clone produced the results quoted above. `request.auser()` goes through the same `get_user()`, so it shares these behaviours (from reading the code, not tested).

---

**Summary:** Standards: 5 findings, no hard violations; the worst within the axis is the repeated `session_hash` test in `get_user` (the last item is a correctness note, outside this axis). Spec: 5 findings; the worst is the unguarded `get_session_auth_fallback_hash()` call, which turns ordinary session invalidation into a repeating 500 for user models that only implement `get_session_auth_hash()`.
