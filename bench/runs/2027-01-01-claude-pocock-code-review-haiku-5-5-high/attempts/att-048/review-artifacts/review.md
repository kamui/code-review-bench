# Code review: `main...review-head` (django/django#16631, head 2396933ca9)

Fixed point: `main` (9b224579875e30203d079cc2fee83b116d98eb78). Commit list: `2396933ca9 Fixed #34384 -- Fixed session validation when rotation secret keys.` Diff: 6 files, +69 / -7.
Spec source: the commit message and the release-note entry in `docs/releases/4.1.8.txt`. The text of issue #34384 is not in the packet.

## Standards

### (a) Documented-standard breaches

**No HARD violations found.** Checked and passing:
- `django/contrib/auth/base_user.py:5-9` and `tests/auth_tests/test_basic.py:1-3`: the new `from django.conf import settings` import is in the right group and order (coding-style, Imports). `settings` is only read inside a method, so the "no top-level settings access" rule (coding-style, `django.conf.settings`) is not broken.
- `docs/ref/contrib/auth.txt:711` and `docs/topics/auth/customizing.txt:725-731`: the version annotations are self-contained blocks placed at the end of the section or directly under the method, as writing-documentation requires.
- `docs/releases/4.1.8.txt:12-13`: the ticket reference uses `:ticket:`, which the docs reserve for patch release notes.
- No "we" in the new comments (`django/contrib/auth/__init__.py:210-212`). No booleans asserted in the new test, so the `assertIs` rule does not apply.
- `tests/auth_tests/test_basic.py:142`: the new test has no docstring, which matches the neighbouring `TestGetUser` tests.

**JUDGEMENT calls against the docs:**
- `docs/ref/contrib/auth.txt:700-701`: the `:meth:` target is split with a backslash continuation to stay inside the 80-column rule. The repo has no other instance of this pattern (`git grep` found only this one). I could not build the docs to confirm it renders, so rewording the sentence so the target fits on one line would be safer.
- `docs/ref/contrib/auth.txt:698-700` and `docs/topics/auth/customizing.txt:730`: neither says that `get_user()` now calls `cycle_key()` and rewrites the stored hash. writing-documentation says reference material should describe how the machinery functions. `docs/ref/settings.txt:2294-2313` (the `SECRET_KEY_FALLBACKS` section) is unchanged and also does not mention this side effect.
- Commit subject `Fixed #34384 -- Fixed session validation when rotation secret keys.` reads ungrammatically ("when rotating secret keys"). I did not check it against the committing guidelines, because `committing-code.txt` is not in the allowed list.

### (b) Baseline smells (all JUDGEMENT)

1. **Mysterious Name / misleading:** `django/contrib/auth/base_user.py:141-143`, `get_session_auth_fallback_hash()`. It is a generator that yields one hash per fallback secret, so the singular name misdescribes it. It is also public and documented (`customizing.txt:725-731`), so the name is costly to change later. Consider `get_session_auth_fallback_hashes()` before the API ships.
2. **Hidden temporal coupling:** `django/contrib/auth/__init__.py:202-218`. `session_auth_hash` is bound only in the `else:` branch at line 205 and read at line 218, under the separate guard `if session_hash and any(...)` at line 213. It is correct today, but only because two guards agree. Computing `session_auth_hash = user.get_session_auth_hash()` once before line 202 would remove the conditional binding and the `if not session_hash` restructure (lines 202-204), which is most of the churn in this hunk. The cost is one extra HMAC on requests where the session has no hash.
3. **Mysterious Name (minor):** `__init__.py:201` `session_hash` (stored value), `:205` `session_auth_hash` (freshly computed), and `:215` `fallback_auth_hash` differ by one word but come from three different sources. Names that said where each value comes from would be clearer.
4. **Duplicated Code (minor):** `__init__.py:202` and `:213` both test `session_hash` for truthiness. Both `constant_time_compare(session_hash, …)` calls (`:206`, `:214`) share one shape. Either would be absorbed by the restructure in item 2.
5. **Feature Envy (weak):** `__init__.py:213-215` compares the stored hash against `user`'s hashes. This follows the existing `get_user()` pattern, so I would not act on it.

Not found in this change: Speculative Generality (the `secret=None` parameter at `base_user.py:145` has two real callers), Repeated Switches, Data Clumps, Primitive Obsession, Message Chains, Middle Man, Refused Bequest, Divergent Change, and Shotgun Surgery. The six-file spread is one logical change spanning code and its docs.

## Spec

Spec available: the commit message (`Fixed #34384 -- Fixed session validation when rotation secret keys.`, "Bug in 0dcd549bbe36c060f536ec270d34d9e7d4b8e6c7") and the release-note line in `docs/releases/4.1.8.txt`. This is thin; the issue text was not available.

### (a) Requirements missing or partial

- **Partial: "Fixed session validation when rotation secret keys."** The fix covers the default `AbstractBaseUser` hash only. `get_session_auth_fallback_hash()` calls `self._get_session_auth_hash(secret=...)`, which bypasses any subclass override of `get_session_auth_hash()`. A user model that overrides `get_session_auth_hash()` therefore still has its sessions flushed after a key rotation. See (c)(2).
- No other requirement is missing. The release-note entry in `docs/releases/4.1.8.txt` is present and matches the spec's intent.

### (b) Behaviour not asked for (scope creep)

- **New public API and docs.** `get_session_auth_fallback_hash()` is a new public method on `AbstractBaseUser`. It is documented in `docs/topics/auth/customizing.txt` with `versionadded:: 4.1.8`, and `docs/ref/contrib/auth.txt` gets a `versionchanged` note. The spec asks only for the validation fix, not a new documented extension point.
- **Session rewrite and key rotation on a fallback hit.** When a fallback matches, the code calls `request.session.cycle_key()` and rewrites `HASH_SESSION_KEY` to the current-secret hash. The spec says nothing about rotating the session key. The rewrite is arguably needed so the session survives after the fallback is removed, and the test's second phase checks that. It is still a behaviour change beyond "validation".
- **Refactor of the verification expression.** `session_hash_verified = session_hash and constant_time_compare(...)` is rewritten as an explicit `if not session_hash` / `else` branch. This is behaviour-preserving, but it is not needed for the fix beyond introducing `session_auth_hash`.

### (c) Implemented, but the implementation looks wrong

1. **Regression: `AttributeError` for duck-typed user objects.** `get_user` on `main` uses `if hasattr(user, "get_session_auth_hash")`, so user objects that are not `AbstractBaseUser` subclasses are supported.
   - Input state: a user object that defines `get_session_auth_hash()` but not `get_session_auth_fallback_hash()`, with a session whose `HASH_SESSION_KEY` is present but does not match the current hash.
   - On `main`: `session_hash_verified` is falsy, so the session is flushed and `AnonymousUser` is returned.
   - On `review-head`: `if session_hash and any(constant_time_compare(session_hash, h) for h in user.get_session_auth_fallback_hash())` evaluates `user.get_session_auth_fallback_hash()` eagerly, because the outermost iterable of a generator expression is evaluated when the expression is created. This raises `AttributeError`. It happens even when `SECRET_KEY_FALLBACKS` is empty, so it is a regression for every such user on a hash mismatch, not only during rotation.

2. **Fallback ignores overridden `get_session_auth_hash()`.** `get_session_auth_hash()` is the documented hash used for validation (`customizing.txt`, "Returns an HMAC of the password field"). The primary check calls `user.get_session_auth_hash()`, which dispatches to a subclass override. The fallback calls `self._get_session_auth_hash(secret=...)` directly, which always computes the base HMAC.
   - Input state: a subclass that overrides `get_session_auth_hash()`, a session created under the old `SECRET_KEY`, and `SECRET_KEY_FALLBACKS=[old]` with a new `SECRET_KEY`.
   - Wrong outcome: the fallback hash never equals the session's stored hash, so the session is flushed and the user is logged out. The reported bug remains for that class.

No other issues found. Nothing in the diff appears to change behaviour for users with an empty `SECRET_KEY_FALLBACKS` on a standard `AbstractBaseUser` subclass, apart from the `AttributeError` case in (c)(1).

## Summary

- **Standards:** 8 findings (0 hard violations; 3 documented-standard judgement calls, 5 baseline-smell judgement calls). Worst issue within the axis: hidden temporal coupling of `session_auth_hash` in `django/contrib/auth/__init__.py:202-218`.
- **Spec:** 6 findings (1 partial requirement, 3 scope-creep items, 2 implementation concerns). Worst issue within the axis: the `AttributeError` regression for user objects without `get_session_auth_fallback_hash()` at `django/contrib/auth/__init__.py:213-215`.
