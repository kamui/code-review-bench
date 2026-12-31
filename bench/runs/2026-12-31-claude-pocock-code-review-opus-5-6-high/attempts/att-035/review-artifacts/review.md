# Review of `main...review-head` (django/django#16631)

## Standards

One hard but minor violation and five judgement calls. The rest conforms.

**1. `docs/releases/4.1.8.txt:13`: the setting isn't semantically marked up** (hard violation, minor)

- **Rule:** `writing-documentation.txt`, "the more semantic markup you can add the better". Its own example replaces a literal setting name with `:setting:`.
- **Hunk:** ``` secret keys with ``SECRET_KEY_FALLBACKS`` (:ticket:`34384`). ```
- **Why it matters:** The reader gets no link. `docs/releases/4.1.txt:374` already uses `:setting:` for this setting.
- **Fix:** Use ``` :setting:`SECRET_KEY_FALLBACKS` ```, re-wrapping if needed.

**2. `docs/topics/auth/customizing.txt:730`: same markup rule** (judgement call)

- **Rule:** `writing-documentation.txt`, "the more semantic markup you can add the better".
- **Hunk:** ``` Used by ``get_user()``. ```
- **Why it matters:** `django.contrib.auth.get_user()` is a documented function, and the bare name could be confused with a backend's `get_user()`.
- **Fix:** Use ``` :func:`django.contrib.auth.get_user` ```.

**3. `django/contrib/auth/__init__.py:213-216`: possible undocumented incompatibility** (judgement call)

- **Rule:** `submitting-patches.txt`, All code changes: "If the change is backwards incompatible in any way, is there a note in the release notes".
- **Hunk:** `for fallback_auth_hash in user.get_session_auth_fallback_hash()`
- **Why it matters:** The guard only checks `hasattr(user, "get_session_auth_hash")`. A custom user that defines that method without extending `AbstractBaseUser` now gets an `AttributeError` on a hash mismatch, for example after a password change. Previously the session was flushed.
- **Fix:** Guard the new method, or add a release note.

**4. `tests/auth_tests/test_basic.py:143-164`: missing branch coverage** (judgement call)

- **Rule:** `submitting-patches.txt`, New Features: "Are there tests to 'exercise' all of the new code?" This is a judgement call because the patch is a bug fix that also adds a public method.
- **Why it matters:** The only new test covers a matching fallback. Nothing in `auth_tests` covers `get_user()` with fallbacks configured but none matching, which is the security-relevant rejection path.
- **Fix:** Add a case with a non-matching fallback that asserts `AnonymousUser` and a flushed session.

**5. `django/contrib/auth/base_user.py:141-143`: no docstring on a new public method** (judgement call)

- **Rule:** `coding-style.txt`, "follow the style of existing docstrings and PEP 257". PEP 257 asks for docstrings on public methods.
- **Hunk:** `def get_session_auth_fallback_hash(self):`
- **Why it matters:** Its sibling `get_session_auth_hash()` has one, though some nearby methods don't.
- **Fix:** Add `"""Yield an HMAC of the password field for each fallback secret key."""`, laid out like the neighbouring docstrings.

**6. `django/contrib/auth/base_user.py:141`: possible Mysterious Name** (baseline smell, judgement call)

- **Hunk:** `def get_session_auth_fallback_hash(self):`
- **Why it matters:** The singular `get_…_hash` is a generator of several hashes. It parallels `get_session_auth_hash()`, which returns a string, so callers could misuse it. The name becomes public API in 4.1.8.
- **Fix:** Use a plural, such as `get_session_auth_fallback_hashes()`.

**Checked and conforming:** the commit message format, tense and length are fine ("rotation" is a typo for "rotating", which no documented rule covers). The release note is present, the `versionadded`/`versionchanged` annotations are in place, `settings` is accessed lazily, and there is a regression test. The docs build was not run.

## Spec

The packet links ticket #34384 but doesn't include its text. The spec used here is the author's stated intent (PR title, commit message and release note) and the key-rotation and session behaviour already documented on `main`.

The core requirement is met: with the default `AbstractBaseUser`, an old-key session survives rotation and is re-hashed with the new key. Four gaps remain. Only finding 1 is a regression. In 2–4, `main` also loses the session, so they are incomplete parts of the fix.

**1. (c) `django/contrib/auth/__init__.py:215`: a custom user model without the new method crashes on hash mismatch (regression)**

> "If your AUTH_USER_MODEL inherits from AbstractBaseUser **or implements its own get_session_auth_hash() method** … This allows a user to log out all of their sessions by changing their password." (`docs/topics/auth/default.txt`)

- **Problem:** the guard at line 200 only checks for `get_session_auth_hash`, but line 215 calls `get_session_auth_fallback_hash()` whenever the current hash doesn't match.
- **Trigger:** a user model that doesn't inherit from `AbstractBaseUser`, plus any mismatch such as a password change. `SECRET_KEY_FALLBACKS` can be empty.
- **Reproduced with:** a stub user returned from a patched backend.
- **Why it matters:** The result is an `AttributeError`, where `main` returns `AnonymousUser`. The session is never flushed, so every request that loads the user fails.
- **Fix:** Treat a missing method as having no fallbacks, and add a test.

**2. (c) `django/contrib/auth/__init__.py:217`: rotation still logs users out on a 5xx or parallel request**

> "Fixed a bug in Django 4.1 that caused invalidation of sessions when rotating secret keys" (`docs/releases/4.1.8.txt`)

- **Problem:** with server-side session backends, `cycle_key()` deletes the old session immediately. The replacement data and cookie are only written in `SessionMiddleware.process_response`.
- **5xx:** the middleware skips the save when the status is 500 or above. If the first request after rotation returns 500, the next one is anonymous and the session data is gone. Without rotation, the session survives the same 500. Reproduced.
- **Parallel requests:** a second request with the old cookie is anonymous, and its response deletes `sessionid`. This was simulated sequentially. If that response arrives last, it would also remove the new cookie (inferred, not run).
- **Why it matters:** Users are still logged out and lose session data during a rotation that is meant to preserve sessions. No spec line asks for a new session key, though the new test asserts one.
- **Fix:** Update only `HASH_SESSION_KEY` and drop `cycle_key()`, or explicitly accept this trade-off.

**3. (a) `django/contrib/auth/__init__.py:106-116`: `login()` ignores fallbacks** (unchanged code)

> "secret key values must be rotated to avoid invalidating existing sessions" (`docs/topics/auth/default.txt`)

- **Trigger:** a user with an old-key session posts to the default `LoginView`, which doesn't load `request.user` first. Reproduced.
- **Why it matters:** `login()` compares only the current hash and flushes the session. The user ends up logged in, but their session data (a `cart` value in the reproduction) is lost. It is kept without rotation.
- **Fix:** Accept fallback hashes in this comparison too.

**4. (a) `docs/topics/auth/customizing.txt:725-730`: overriding the hash requires an undocumented second override**

> "or implements its own get_session_auth_hash() method" (`docs/topics/auth/default.txt`)

- **Trigger:** an `AbstractBaseUser` subclass overrides `get_session_auth_hash()` with its own `SECRET_KEY`-based HMAC. Reproduced.
- **Why it matters:** The inherited fallback method yields default hashes that never match, so rotation still logs the user out.
- **Fix:** Document that both methods must be overridden together.

**Scope creep:** nothing beyond the `cycle_key()` point in finding 2. The new public method and its docs support the fix.

**Checks run:** `tests/runtests.py auth_tests.test_basic --settings=test_sqlite` passed (13 tests). A scratch script exercised the four findings.

## Summary

Standards: 6 findings, the worst being the release note's unlinked setting name (the only hard violation, and minor). Spec: 4 findings, the worst being the `AttributeError` for custom user models that don't define `get_session_auth_fallback_hash()`.
