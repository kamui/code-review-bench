Fallback-secret session check looks right; one compat risk.

`django/contrib/auth/__init__.py:L215: 🟡 risk: `user.get_session_auth_fallback_hash()` called unguarded. Custom user models that duck-type `get_session_auth_hash` without subclassing `AbstractBaseUser` now raise `AttributeError` on hash mismatch instead of flushing the session. Guard with `hasattr(user, "get_session_auth_fallback_hash")`.`
