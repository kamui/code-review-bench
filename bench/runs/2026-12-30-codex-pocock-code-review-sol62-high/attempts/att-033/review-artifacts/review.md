## Standards

- **Documented standard, judgment call** — `django/contrib/auth/base_user.py:141` The new public method `get_session_auth_fallback_hash()` lacks a docstring. `docs/internals/contributing/writing-code/coding-style.txt:101` calls for following PEP 257 and the style of existing docstrings. Document that the method yields one session authentication hash per fallback secret.

- **Documented standard, judgment call** — `docs/releases/4.1.8.txt:13` Both `SECRET_KEY_FALLBACKS` here and `get_user()` in `docs/topics/auth/customizing.txt:730` use literal markup, so readers lose the links to their definitions. `docs/internals/contributing/writing-documentation.txt:194–212,283` favors semantic links. Use `` :setting:`SECRET_KEY_FALLBACKS` `` and `` :func:`~django.contrib.auth.get_user` ``.

- **Possible Duplicated Code, judgment call** — `tests/auth_tests/test_basic.py:143` Lines 143–149 repeat the preceding test’s setup, including `self.client.login(username="testuser", password="testpw")` and `request.session = self.client.session`. Lines 155–157 and 162–164 repeat `user = get_user(request)`, `self.assertIsInstance(user, User)` and `self.assertEqual(user.username, created_user.username)`. Consider a shared helper for the authenticated request setup and another for the user assertions.

## Spec

- **High — Custom users can raise `AttributeError` during session validation** — `django/contrib/auth/__init__.py:215` The documented contract includes a user model that “implements its own `get_session_auth_hash()` method” (`docs/topics/auth/default.txt:921`). Whenever a nonempty session hash fails verification, `get_user()` calls `get_session_auth_fallback_hash()` even with the default empty fallback list. For a model that implements only the original method, a password change now causes an exception on the next authenticated request instead of logging the user out. Treat an absent fallback method as an empty set of candidates so verification failure still flushes the session and returns `AnonymousUser`.

**Summary** — Standards 3 findings, all judgment calls, with the missing public method docstring the main concern. Spec 1 finding, a high-severity exception during custom user session validation.
