`django/contrib/auth/__init__.py:L215: 🔴 bug: fallback path calls user.get_session_auth_fallback_hash() unguarded. User objects with get_session_auth_hash but no fallback method (non-AbstractBaseUser) raise AttributeError on stale session → 500 instead of flush. Guard with hasattr(user, "get_session_auth_fallback_hash").`

`django/contrib/auth/__init__.py:L218: 🟡 risk: session_auth_hash only bound in else-branch (L205). Safe only because session_hash short-circuits the any() guard. Compute session_auth_hash before the if-block.`

`django/contrib/auth/base_user.py:L141: 🟡 risk: fallback bypasses subclass overrides of get_session_auth_hash. _get_session_auth_hash uses base formula, so customized hashes get no fallback and silently flush. Document limitation or let fallback reuse overridden hash logic.`

`tests/auth_tests/test_basic.py:L143: 🔵 nit: no test for fallback miss → flush path, or for user without fallback method. Add case with wrong fallback secret asserting AnonymousUser.`
