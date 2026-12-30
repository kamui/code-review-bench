## Review: django/django#16631 — Fixed session validation when rotating secret keys

**Reviewed ref:** `review-head` at `2396933ca99c6bfb53bda9e53968760316646e01` (merge base `main` at `9b224579875e30203d079cc2fee83b116d98eb78`). The checkout was clean before verification and remained clean afterward.

### Context

The change allows sessions authenticated under an old `SECRET_KEY` to survive rotation when that key is listed in `SECRET_KEY_FALLBACKS`. On a fallback match, `get_user()` rotates the session key and refreshes its auth hash under the current secret.

### Findings

#### Required: Guard the new fallback method for existing custom user objects

**File:** `django/contrib/auth/__init__.py:215`

`get_user()` only checks that a returned user has the pre-existing `get_session_auth_hash()` method, but now unconditionally calls `get_session_auth_fallback_hash()` whenever a nonempty session hash fails the current hash check. A custom backend user object that implements the existing method without inheriting `AbstractBaseUser` will therefore raise `AttributeError` on a stale or invalid session instead of having that session flushed as before. This can turn an ordinary invalid session into a request failure, including when `SECRET_KEY_FALLBACKS` is empty.

**Suggested fix:** Treat the fallback method as optional for legacy user objects: only try it when present, and retain the existing flush-and-anonymize behavior otherwise. Add a test for a custom user object with only `get_session_auth_hash()`.

#### Required: Preserve custom session hash behavior during fallback verification

**File:** `django/contrib/auth/base_user.py:143`

A custom `AbstractBaseUser` subclass can override the documented `get_session_auth_hash()` to include state beyond `password`. The newly inherited `get_session_auth_fallback_hash()` bypasses that override and generates only the base password HMAC, so sessions produced by the custom method cannot match any fallback hash and are flushed during secret rotation. This makes rotation invalidate sessions for such supported custom user models despite retaining the old key in `SECRET_KEY_FALLBACKS`.

**Suggested fix:** Define a fallback API that lets custom hash implementations generate corresponding hashes under each fallback secret, and document the override contract. Add a test for a custom user hash implementation across secret rotation.

### Five-axis review

- **Correctness:** The standard user flow is covered by the added test, but the two custom-user compatibility cases above are not handled.
- **Readability and simplicity:** The new session flow is straightforward and follows the existing `get_user()` structure.
- **Architecture:** The fallback method is added to the shared user base API; its relationship to custom implementations of the existing hash method needs to be explicit and functional.
- **Security:** No new security vulnerability found in the reviewed changes. Fallback verification is limited to configured secrets and uses constant-time comparisons.
- **Performance:** The change computes the current hash and then checks fallbacks only after a mismatch. Work grows with the configured fallback list, consistent with the setting's existing tradeoff.

### Verification

- `git status --porcelain=v1` was empty before and after the focused test run; `HEAD` matched the reviewed ref.
- Ran `PYTHONPATH=<clone> <clone-cache>/venv/bin/python tests/runtests.py auth_tests.test_basic.TestGetUser --settings=test_sqlite`: 3 tests passed.
- The condition inversion experiment was not performed because the task did not explicitly permit testing a disposable mutated copy.

### Verdict

**Request changes.** Address the custom-user fallback compatibility issues before merging.
