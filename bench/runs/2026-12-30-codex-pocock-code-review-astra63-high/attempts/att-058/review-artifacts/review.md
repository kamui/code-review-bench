## Standards

**Hard violation, highest priority** — `django/contrib/auth/__init__.py:213–215`. `docs/internals/release-process.txt:18–22` requires backward compatibility for patch releases. On a nonempty hash mismatch, `get_user()` calls `user.get_session_auth_fallback_hash()` even when no fallback keys are configured. A custom user implementing only `get_session_auth_hash()` now raises `AttributeError` during session validation after a password change. Treat an absent fallback method as yielding no candidates and add a regression test for this custom user.

**Possible Mysterious Name, judgment call** — `django/contrib/auth/base_user.py:141–143`. `def get_session_auth_fallback_hash(self):` yields multiple hashes, while the similarly named `get_session_auth_hash()` returns one string. Consider `get_session_auth_fallback_hashes()` and a brief docstring describing the iterator before the API ships.

**Documentation guideline, low priority** — `docs/topics/auth/customizing.txt:730` and `docs/releases/4.1.8.txt:13`. `docs/internals/contributing/writing-documentation.txt:194–212,277–283` favors semantic Sphinx links. The bare `get_user()` reference is ambiguous because authentication backends also define that method. The release note gives readers no link to the setting. Use ``:func:`~django.contrib.auth.get_user` `` in the user model docs and ``:setting:`SECRET_KEY_FALLBACKS` `` in the release note.

**Possible Duplicated Code, judgment call** — `tests/auth_tests/test_basic.py:144–149,155–157,162–164`. The new test copies the neighboring test’s setup from `created_user = User.objects.create_user(` through `request.session = self.client.session` and repeats `self.assertIsInstance(user, User)` and `self.assertEqual(user.username, created_user.username)` in both settings contexts. Changes to authenticated request setup now need to be made in both tests. Consider a shared helper for creating the authenticated request, consistent with `docs/misc/design-philosophies.txt:52–63`.

## Spec

The packet includes the PR title and a link to #34384. I used the title and the session and key-rotation requirements in `main`’s `docs/topics/auth/default.txt` and `docs/ref/settings.txt`.

**Medium — Partial requirement** — `django/contrib/auth/__init__.py:213–218`. `docs/topics/auth/default.txt:962–964` says “secret key values must be rotated to avoid invalidating existing sessions when updating your site to use a new secret.” The patch adds fallback validation only to `get_user()`. A direct POST to the default `LoginView` can reach `login()` before Django evaluates the lazy `request.user`. Even for the same user, `login()` at lines 106–116 compares only the current hash and flushes all session data on a mismatch. Share fallback validation with `login()` and preserve session data when the user ID and a fallback hash match.

**High — Incorrect implementation** — `django/contrib/auth/__init__.py:215`. `docs/topics/auth/default.txt:920–927` covers a user model that “implements its own `get_session_auth_hash()` method” and says “This allows a user to log out all of their sessions by changing their password.” After a password change, a standalone model with only that method raises `AttributeError` because `get_user()` assumes it also implements `get_session_auth_fallback_hash()`, even with an empty fallback list. Treat an absent fallback method as no matches and let the existing session flush run.

**Medium — Incorrect implementation** — `django/contrib/auth/__init__.py:217`. `docs/topics/auth/default.txt:962–964` says “secret key values must be rotated to avoid invalidating existing sessions when updating your site to use a new secret.” On a fallback match, `cycle_key()` immediately deletes the old server-side session (`django/contrib/sessions/backends/base.py:298–307`). If that request returns a 5xx response, `SessionMiddleware` skips setting the replacement cookie (`django/contrib/sessions/middleware.py:55–68`). The browser keeps a deleted session ID and the user loses the session. Update the hash in place or defer cycling until the response can set the cookie.

No scope creep identified. All 188 focused SQLite tests in `auth_tests.test_basic`, `auth_tests.test_auth_backends`, and `auth_tests.test_views` passed. The edge cases above were identified by code inspection.

**Summary** — Standards has 4 findings, led by the patch-release compatibility break for custom users. Spec has 3 findings, led by the `AttributeError` during password-change invalidation.
