## Standards

**Hard violation — Custom users can break on a patch upgrade.** `django/contrib/auth/__init__.py:213–215`

`docs/internals/release-process.txt:18–22` requires backward compatibility for patch releases. `docs/topics/auth/default.txt:920–927` supports custom users that implement `get_session_auth_hash()` without inheriting `AbstractBaseUser`. After a password change, a stale session hash now triggers a call to the missing `get_session_auth_fallback_hash()` method, raising `AttributeError` even when no fallback keys are configured. Treat a missing fallback method as an empty iterable and test that Django flushes the session and returns `AnonymousUser`.

**Documentation guidance (judgment call) — Link the function and setting.** `docs/topics/auth/customizing.txt:730` and `docs/releases/4.1.8.txt:13`

`docs/internals/contributing/writing-documentation.txt:194–212,283` favors semantic links. The plain `get_user()` reference is ambiguous because authentication backends also define a method with that name. Use `` :func:`~django.contrib.auth.get_user` `` in the method documentation and `` :setting:`SECRET_KEY_FALLBACKS` `` in the release note.

**Possible Duplicated Code (judgment call) — Share the authenticated request setup.** `tests/auth_tests/test_basic.py:144–149,155–157,162–164`

The new test repeats `self.client.login(username="testuser", password="testpw")` and `request.session = self.client.session` from `test_get_user()`. Both rotation phases repeat `self.assertIsInstance(user, User)` and `self.assertEqual(user.username, created_user.username)`. Extract a helper that returns the user and authenticated request, then use `self.assertEqual(get_user(request), created_user)` in each phase to check identity directly.

## Spec

The packet supplied the PR title and no issue body. This review uses the stated key rotation fix and Django’s session validation documentation on `main`.

### Partial requirement

**P2 — Same-user login can still discard a valid session.** `django/contrib/auth/__init__.py:213–218`

The fallback check runs only in `get_user()`. If `login()` runs before Django evaluates the lazy `request.user`, the check at lines 106–116 compares the stored hash only against the current key. It flushes the same user’s session and loses application data even when the previous key is in `SECRET_KEY_FALLBACKS`. Share fallback verification between both paths and test that a same-user login preserves session data after rotation.

> “secret key values must be rotated to avoid invalidating existing sessions when updating your site to use a new secret.” — `docs/topics/auth/default.txt:962–964`

### Scope creep

None identified.

### Incorrect implementation

**P1 — A stale session can raise `AttributeError` instead of returning `AnonymousUser`.** `django/contrib/auth/__init__.py:213–215`

When a nonempty session hash fails validation, `get_user()` assumes that every user implementing `get_session_auth_hash()` also implements `get_session_auth_fallback_hash()`. A password change can therefore break subsequent requests for custom users even with `SECRET_KEY_FALLBACKS` empty. Skip fallback verification when the method is absent and add a regression test that checks both the session flush and the anonymous result.

> “If your `AUTH_USER_MODEL` inherits from `AbstractBaseUser` or implements its own `get_session_auth_hash()` method, authenticated sessions will include the hash returned by this function.” — `docs/topics/auth/default.txt:920–923`
>
> “Returns an instance of `AnonymousUser` … if the session auth hash doesn't validate.” — `docs/ref/contrib/auth.txt:700–704` on `main`

**Verification** — 31 focused SQLite tests passed. The async middleware test `test_auser` stalled in both parallel and serial runs and remains unverified.

**Summary** — Standards has 3 findings, led by the patch compatibility break for custom users. Spec has 2 findings, led by the P1 exception on stale custom-user sessions.
