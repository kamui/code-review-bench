## Standards

**Documented guidance on semantic markup** — [docs/releases/4.1.8.txt:13](docs/releases/4.1.8.txt:13) and [docs/topics/auth/customizing.txt:730](docs/topics/auth/customizing.txt:730) render `SECRET_KEY_FALLBACKS` and `get_user()` as plain code, leaving readers without links to their definitions. Django’s [documentation guide](docs/internals/contributing/writing-documentation.txt:193) prefers semantic markup and [specifies the setting role](docs/internals/contributing/writing-documentation.txt:283). Use `` :setting:`SECRET_KEY_FALLBACKS` `` and `` :func:`~django.contrib.auth.get_user` ``.

**Possible Duplicated Code (judgment call)** — [tests/auth_tests/test_basic.py:144–149](tests/auth_tests/test_basic.py:144) repeats the setup in `test_get_user()` from `created_user = User.objects.create_user(` through `request.session = self.client.session`. Lines 155–157 and 162–164 also repeat `user = get_user(request)` and the same type and username assertions. Consider a shared helper for the authenticated request and `self.assertEqual(get_user(request), created_user)` in each phase.

## Spec

**P1 — Custom users can raise `AttributeError` after key rotation.** [django/contrib/auth/__init__.py:215](django/contrib/auth/__init__.py:215) calls `user.get_session_auth_fallback_hash()` whenever a nonempty session hash fails verification, even with an empty fallback list. Django supports [custom users that implement `get_session_auth_hash()` independently of `AbstractBaseUser`](docs/topics/auth/default.txt:920). If they lack the new method, rotation or a password change can cause an HTTP 500. Treat a missing fallback method as an empty iterable so Django flushes the invalid session and returns `AnonymousUser`.

The documented rotation procedure says “In order to rotate your secret keys, set a new `SECRET_KEY` and move the previous value to the beginning of `SECRET_KEY_FALLBACKS`.” [docs/ref/settings.txt:2304](docs/ref/settings.txt:2304)

**Summary** — Standards has 2 findings, with missing documentation links the main issue. Spec has 1 finding, a P1 request failure for custom users.
