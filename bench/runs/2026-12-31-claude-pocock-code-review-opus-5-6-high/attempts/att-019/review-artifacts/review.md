# Code review: `main...review-head` (django/django#16631)

Fixed point: `main` (`9b22457987`). One commit: `2396933ca9` "Fixed #34384 -- Fixed session validation when rotation secret keys."

## Standards

There is one documented-checklist breach (hard) and five judgement calls. Line numbers are at `review-head`.

1. **Backwards-incompatible requirement on custom user models has no release note, and the docs now contradict it**
   - **Type:** Hard violation (patch review checklist).
   - **Location:** `django/contrib/auth/__init__.py:213-216`. The note is missing from `docs/releases/4.1.8.txt:12-13`, and `docs/topics/auth/default.txt:920-923` is now out of date.
   - **Standard:** `docs/internals/contributing/writing-code/submitting-patches.txt:300-301`: "If the change is backwards incompatible in any way, is there a note in the release notes (`docs/releases/A.B.txt`)?" Also lines 110-112: a patch that "modifies behavior of an existing feature … should also contain documentation."
   - **Hunk:**
     ```python
     if session_hash and any(
         constant_time_compare(session_hash, fallback_auth_hash)
         for fallback_auth_hash in user.get_session_auth_fallback_hash()
     ):
     ```
   - **Why it matters:** The enclosing guard is still `if hasattr(user, "get_session_auth_hash")` (line 200). `default.txt:920-923` explicitly supports a user model that "inherits from `AbstractBaseUser` **or implements its own** `get_session_auth_hash()`". A model in the second group has no `get_session_auth_fallback_hash()`. When its session hash stops matching (e.g. after a password change), `get_user()` now raises `AttributeError`, where it used to flush the session and return `AnonymousUser`. This happens even when `SECRET_KEY_FALLBACKS` is empty, and it is slated for a patch release. The release note mentions neither the new requirement nor the new public method.
   - **Suggested fix:** Preferably guard the call so models without the method keep the old behaviour, e.g. `hasattr(user, "get_session_auth_fallback_hash")`. Otherwise, add a release note. Either way, mention the new method in `default.txt` next to `get_session_auth_hash()`.

2. **No test for a session that matches no fallback key**
   - **Type:** Judgement call. The rule sits under "New Features", but the patch does add a public method marked `versionadded`.
   - **Location:** `tests/auth_tests/test_basic.py:143-164`
   - **Standard:** `docs/internals/contributing/writing-code/submitting-patches.txt:281`: "Are there tests to "exercise" all of the new code?"
   - **Hunk:**
     ```python
     with override_settings(
         SECRET_KEY="newsecret",
         SECRET_KEY_FALLBACKS=[settings.SECRET_KEY],
     ):
         user = get_user(request)
         self.assertIsInstance(user, User)
     ```
   - **Why it matters:** Only the accepting path is covered. This is the only auth session test that sets `SECRET_KEY_FALLBACKS`; the others are in `test_tokens.py`. Nothing checks that a session is still rejected when fallbacks are set but none match, such as after a password change. That is the security-relevant half of the new condition.
   - **Suggested fix:** Add a case with a non-matching fallback (or a changed password) that asserts `AnonymousUser` and a flushed session.

3. **Setting not marked up as a link in the release note**
   - **Type:** Judgement call. The guideline is phrased as "the more … the better".
   - **Location:** `docs/releases/4.1.8.txt:12-13`
   - **Standard:** `docs/internals/contributing/writing-documentation.txt:194-208`: "the more semantic markup you can add the better". Its example prefers ``:setting:`INSTALLED_APPS` `` over the plain literal.
   - **Hunk:**
     ```rst
     * Fixed a bug in Django 4.1 that caused invalidation of sessions when rotating
       secret keys with ``SECRET_KEY_FALLBACKS`` (:ticket:`34384`).
     ```
   - **Why it matters:** Readers get no link to the setting. The patch's other two docs files do use `:setting:`.
   - **Suggested fix:** Use ``:setting:`SECRET_KEY_FALLBACKS` ``.

4. **`get_user()` is an unlinked and ambiguous reference**
   - **Type:** Judgement call (same guideline as finding 3).
   - **Location:** `docs/topics/auth/customizing.txt:729-730`
   - **Standard:** `docs/internals/contributing/writing-documentation.txt:194-208`, as quoted above.
   - **Hunk:**
     ```rst
     Yields the HMAC of the password field using
     :setting:`SECRET_KEY_FALLBACKS`. Used by ``get_user()``.
     ```
   - **Why it matters:** The auth docs also use ``get_user()`` for the authentication backend method (`docs/ref/contrib/auth.txt:695`, `:706`). A reader can't tell that this means `django.contrib.auth.get_user()`, which has its own `.. function::` entry to link to.
   - **Suggested fix:** Use ``:func:`django.contrib.auth.get_user` ``.

5. **Possible Mysterious Name: `get_session_auth_fallback_hash`**
   - **Type:** Judgement call (baseline smell).
   - **Location:** `django/contrib/auth/base_user.py:141-143`
   - **Hunk:**
     ```python
     def get_session_auth_fallback_hash(self):
         for fallback_secret in settings.SECRET_KEY_FALLBACKS:
             yield self._get_session_auth_hash(secret=fallback_secret)
     ```
   - **Why it matters:** The singular `get_…_hash` reads like its sibling `get_session_auth_hash()`, which returns a string. This one is a generator yielding zero or more hashes. Someone overriding it could return a single string, and `any(...)` in `get_user()` would then silently compare against each character. There is also no docstring to say otherwise, though the sibling has one. The name is a documented public API, so it will be hard to change once released.
   - **Suggested fix:** Use a plural name such as `get_session_auth_fallback_hashes()`, or at least add a docstring such as "Yield an HMAC of the password field for each fallback secret key."

6. **Typo in the commit subject**
   - **Type:** Judgement call (minor). The guidelines cover tense and format, not grammar.
   - **Location:** Commit `2396933ca9`, subject line.
   - **Standard:** `docs/internals/contributing/writing-code/submitting-patches.txt:307-308` and `docs/internals/contributing/committing-code.txt:121-131` (commit message guidelines).
   - **Quoted:** "Fixed #34384 -- Fixed session validation when **rotation** secret keys."
   - **Why it matters:** Trac posts the message to the ticket (`committing-code.txt:157-162`), and published history can't be rewritten (lines 107-109).
   - **Suggested fix:** Change it to "when rotating secret keys" before merging.

## Spec

Spec source: the intent stated in the pull request title and commit message. The packet links ticket #34384 but does not include its text, so requirements stated only in the ticket were not checked. Findings that lean on existing project docs say so.

The core request is met. With the old key in `SECRET_KEY_FALLBACKS`, the first request after rotation keeps the user logged in, and the stored hash is upgraded to the new key. There are four problems around that core.

1. **`get_user()` crashes for user classes that implement only `get_session_auth_hash()`**
   - **Category / severity:** (c) implementation looks wrong; high (regression)
   - **Location:** `django/contrib/auth/__init__.py:213-216`; the guard is at line 200
   - **Spec:** "Fixed session validation when rotation secret keys."
   - **Supporting document:** `docs/topics/auth/default.txt:920-923` on `main` supports a user model that "inherits from `AbstractBaseUser` **or implements its own** `get_session_auth_hash()` method". This finding rests on that text plus the regression from `main`.
   - **Scenario:** The user class defines `get_session_auth_hash()` but does not inherit from `AbstractBaseUser`. A session hash stops matching, for example after a password change. `SECRET_KEY_FALLBACKS` is empty.
   - **Result (ran it):** `review-head` raises `AttributeError: 'Duck' object has no attribute 'get_session_auth_fallback_hash'`. `main` returns `AnonymousUser`.
   - **Why it matters:** An ordinary logout becomes an exception, even for projects that never rotate keys. The flush is never reached, so every later request with that session should fail the same way (inferred by reading). The change is also slated for the 4.1.8 bugfix release, where a new mandatory method is unexpected.
   - **Suggested fix:** Only consult fallbacks when the method exists, for example `getattr(user, "get_session_auth_fallback_hash", None)`. Otherwise flush as before. Add a test.

2. **`cycle_key()` during validation can still log users out while rotating**
   - **Category / severity:** (c) implementation looks wrong; medium. The key cycling itself is also unrequested (b).
   - **Location:** `django/contrib/auth/__init__.py:217`
   - **Spec:** "Fixed session validation when rotation secret keys."
   - **Supporting document:** The release note at `docs/releases/4.1.8.txt:12-13` describes the bug as "invalidation of sessions when rotating secret keys".
   - **Cause:** `cycle_key()` deletes the old session row immediately (`django/contrib/sessions/backends/base.py:298-307`). The client only learns the new key if the response is saved and sets the cookie.
   - **Scenario A, 5xx response (ran it):** The first request after rotation reads `request.user`, then the view returns a 500. `SessionMiddleware` skips the save and the cookie for 5xx responses (`django/contrib/sessions/middleware.py:57`). The next request is anonymous, and the session data is lost. The same 500 without a rotation leaves the user logged in.
   - **Scenario B, overlapping requests (ran it, simulated sequentially):** Two requests carry the same old cookie, and the second loads its session after the first has cycled the key. The second request is anonymous. Its response also sends `Set-Cookie: sessionid=""; Max-Age=0`. If that arrives last, the browser drops the new cookie and the user is fully logged out (the browser effect is inferred).
   - **Why it matters:** Every active session goes through this path once after a key rotation. Pages that send parallel requests are therefore exposed, and the outcome is the one the change set out to prevent. `main` logs these users out too, so this is an incomplete fix rather than a regression.
   - **Suggested fix:** Update only `request.session[HASH_SESSION_KEY]` and drop `cycle_key()`. A 5xx or a parallel request then simply revalidates against the fallback. The new test's `assertNotEqual(request.session.session_key, prev_session_key)` would need to go. If cycling is deliberate hardening, the commit and docs should say so and state this cost.

3. **Models that override `get_session_auth_hash()` are still logged out on rotation, and the docs don't say so**
   - **Category / severity:** (a) partial; low to medium
   - **Location:** `django/contrib/auth/base_user.py:141-143`; `docs/topics/auth/customizing.txt:725-730`
   - **Spec:** "Fixed session validation when rotation secret keys."
   - **Supporting document:** The `default.txt` text quoted in finding 1 treats a custom hash as supported.
   - **Scenario:** An `AbstractBaseUser` subclass overrides `get_session_auth_hash()` with its own `SECRET_KEY`-based HMAC. The inherited fallback method still yields hashes from the default formula, so none can match.
   - **Result (ran it):** The user is anonymous after rotation, despite a correct `SECRET_KEY_FALLBACKS`.
   - **Why it matters:** The failure is silent. The new docs say only that the method "Yields the HMAC of the password field", with no hint that the two methods must be overridden together.
   - **Suggested fix:** Django can't derive a custom hash automatically, so document the pairing in `customizing.txt` with a short example.

4. **`login()` still checks the session against the current key only**
   - **Category / severity:** (a) partial; low
   - **Location:** `django/contrib/auth/__init__.py:106-116` (unchanged by the diff)
   - **Spec:** "Fixed session validation when rotation secret keys."
   - **Supporting document:** `docs/ref/settings.txt:2304-2307` on `main` says to remove old values from the fallbacks when you are ready to expire the sessions that use them. This finding rests partly on that text.
   - **Scenario:** After rotation, a user with an old-key session logs in again as the same user, before anything in that request has evaluated `request.user`. By default `LoginView` doesn't evaluate it (`django/contrib/auth/views.py:80`, by reading).
   - **Result (ran it, calling `login()` directly):** The session is flushed and other data in it, such as a cart, is lost. Without a rotation the data is kept.
   - **Why it matters:** The user ends up logged in, so the impact is limited to lost session data. The code comment says this flush is for "a different authenticated user", which isn't the case here. `main` behaves the same way.
   - **Suggested fix:** Share one verification helper, covering current key then fallbacks, between `get_user()` and `login()`. Otherwise state that `login()` is out of scope.

Checks run: `auth_tests.test_basic` (13 tests) and `auth_tests sessions_tests signing` (1005 tests) pass on `review-head`. The "ran it" results come from a scratch script kept outside the clone. That script also confirmed that a password change combined with a key rotation still logs the user out, as it should.

## Summary

Standards: 6 findings, the worst being the undocumented backwards-incompatible requirement on custom user models. Spec: 4 findings, the worst being the `AttributeError` in `get_user()` for user classes that implement only `get_session_auth_hash()`.
