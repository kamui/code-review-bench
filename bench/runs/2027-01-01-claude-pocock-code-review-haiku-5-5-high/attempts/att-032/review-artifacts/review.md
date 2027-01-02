# Code review: `main...review-head` (django/django#16631, commit 2396933ca9)

Fixed point: `main` (9b224579875e30203d079cc2fee83b116d98eb78). Head: `review-head` (2396933ca99c6bfb53bda9e53968760316646e01).
Commits: `2396933ca9 Fixed #34384 -- Fixed session validation when rotation secret keys.`

## Standards

Read-only review. Sources: `CONTRIBUTING.rst`, `docs/internals/contributing/writing-code/coding-style.txt`, `unit-tests.txt`, `submitting-patches.txt`, plus the Fowler smell baseline.

1. **Hard violation: regression test doesn't reference its ticket.** `tests/auth_tests/test_basic.py:143`
   - Standard: `docs/internals/contributing/submitting-patches.txt`, "Patch style": "if some tickets are relevant to the code that you've written, mention the ticket numbers in some comments in the test."
   - Quoted: `+    def test_get_user_fallback_secret(self):`
   - Why: This is the regression test for #34384, which appears only in the commit subject and release note.
   - Fix: Add a comment or docstring naming the ticket, e.g. `# Regression test for #34384.`

2. **Judgement call (Mysterious Name): method name implies one hash, but it yields many.** `django/contrib/auth/base_user.py:141`
   - Quoted: `+    def get_session_auth_fallback_hash(self):` with `+        for fallback_secret in settings.SECRET_KEY_FALLBACKS:` and `+            yield self._get_session_auth_hash(secret=fallback_secret)`
   - Why: The name is singular, but the method is a generator yielding one hash per fallback secret. The docs say "Yields the HMAC…", so name and behaviour disagree.
   - Fix: Rename to `get_session_auth_fallback_hashes`. Cheap now, since the method is new. Update `base_user.py`, `django/contrib/auth/__init__.py` line 212, `docs/topics/auth/customizing.txt`, and `docs/ref/contrib/auth.txt`.

3. **Judgement call (Mysterious Name): near-identical names for stored and computed hashes.** `django/contrib/auth/__init__.py:205`
   - Quoted: `+                    session_auth_hash = user.get_session_auth_hash()` alongside the existing `session_hash = request.session.get(HASH_SESSION_KEY)`
   - Why: `session_hash` is the stored value and `session_auth_hash` the freshly computed one, differing by one word. `session_auth_hash` is bound only in the `else` branch (line 205) and read in the fallback branch (line 218); that is safe only because of the `if session_hash and any(...)` guard on line 213, an implicit dependency.
   - Fix: Rename the computed value, e.g. `expected_hash`.

4. **Judgement call, low confidence (Duplicated Code): same comparison in two places.** `django/contrib/auth/__init__.py:206`
   - Quoted: `+                    session_hash_verified = constant_time_compare(` / `+                        session_hash, session_auth_hash` and, at line 214, `+                        constant_time_compare(session_hash, fallback_auth_hash)`
   - Why: Both compare the stored `session_hash` against a freshly computed hash. Small duplication; a helper may not clarify anything.
   - Fix (optional): If extracted, a small `_session_hash_matches(session_hash, candidate)` helper.

5. **Nit: commit subject grammar.** No file (commit `2396933ca9`, subject line)
   - Quoted: `Fixed #34384 -- Fixed session validation when rotation secret keys.`
   - Why: "when rotation secret keys" is ungrammatical; the release note says "when rotating secret keys".
   - Fix: Amend the subject to "when rotating secret keys", after checking the commit-message guidelines (not read here).

6. **Nit: new public method has no docstring.** `django/contrib/auth/base_user.py:141`
   - Standard: `coding-style.txt`, "In docstrings, follow the style of existing docstrings": sibling `get_session_auth_hash` (line 135) has one.
   - Fix: Add a one-line docstring, or fold into the rename in finding 2.

Smells checked and suppressed:
- Middle Man on `get_session_auth_hash` (`base_user.py:139`): suppressed; it is the documented public override point and `get_user` calls it.
- Speculative Generality on `secret=None`: not flagged; the fallback path uses it.
- Shotgun Surgery across six files: suppressed; `submitting-patches.txt` requires tests, docs, and a release note for this bug fix.
- Feature Envy in `get_user`: considered, not flagged.

Checked, no violation: `from django.conf import settings` in `base_user.py:8` is used only inside a method; new comments contain no "we"; release note and `versionadded`/`versionchanged` annotations are present.

Not assessed: `AUTHORS`; RST `\` line continuation in `docs/ref/contrib/auth.txt` lines 698-700 (`writing-documentation.txt` not read); commit-message format (`committing-guidelines` not read).

## Spec

Spec note: The only requirement source is the one-line title, "Fixed #34384 -- Fixed session validation when rotation secret keys." The linked issue text was not supplied, so findings are judged against that line and the diff's own docs.

1. **(c) Implemented, but implementation looks wrong (important).** `django/contrib/auth/base_user.py:141`
   - Spec: "Fixed session validation when rotation secret keys."
   - Why: The fallback path calls `_get_session_auth_hash(secret=...)` directly, bypassing any subclass override of `get_session_auth_hash()`. A user whose override yields a different stored hash will still have valid sessions flushed after rotation, so the title is only partly met for them.
   - Fix: Route fallback verification through the same computation the override uses (e.g. the overridable method accepts an optional `secret`), or document that fallback covers only the default hash.

2. **(a) Partial verification (low).** `tests/auth_tests/test_basic.py:161`
   - Spec: "Fixed session validation when rotation secret keys."
   - Why: The second block calls `get_user()` on the same in-memory `request.session`, so it passes whether or not the updated `HASH_SESSION_KEY` was persisted. Only the match path is covered; no case checks that non-matching fallbacks still log the user out, and there is no multi-fallback case.
   - Fix: Reload the session from the store (e.g. `SessionStore(request.session.session_key)`) before the second `get_user()`. Add a case with non-matching `SECRET_KEY_FALLBACKS` asserting an anonymous user and a flushed session.

3. **(b) Scope creep (nit).** `django/contrib/auth/base_user.py:141` (and `docs/topics/auth/customizing.txt:725-730`)
   - Spec: "Fixed session validation when rotation secret keys." The title asks for a bug fix, not a new public method.
   - Why: `get_session_auth_fallback_hash()` becomes a documented public API (`versionadded:: 4.1.8`), a compatibility commitment beyond the fix.
   - Fix: Make it a private helper (e.g. `_get_session_auth_fallback_hashes`) and drop the public docs section, or keep it public if that API is intended.

4. **(b) Scope creep (nit).** `django/contrib/auth/__init__.py:216`
   - Spec: "Fixed session validation when rotation secret keys." The title does not ask for session-key rotation.
   - Why: On a fallback match the code calls `request.session.cycle_key()` before re-storing the hash. Defensible hygiene, but behaviour beyond the title, and not mentioned in docs or release notes.
   - Fix: Keep if intended and call it out in the release note and `get_user()` docs; otherwise only re-store the hash.

## Summary

- Standards: 6 findings. Worst within axis: hard violation, regression test lacks ticket reference (`tests/auth_tests/test_basic.py:143`).
- Spec: 4 findings. Worst within axis: important, fallback path bypasses subclass `get_session_auth_hash()` overrides (`django/contrib/auth/base_user.py:141`).
