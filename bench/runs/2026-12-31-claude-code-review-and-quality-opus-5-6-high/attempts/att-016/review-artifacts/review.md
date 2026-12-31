# Review: Fixed #34384 -- Fixed session validation when rotation secret keys (django/django#16631)

**Verdict: Request changes.** The core fix is right: a session signed with a key in `SECRET_KEY_FALLBACKS` now validates and its hash is upgraded to the current key. Two things should change before merge:

1. User models that implement only the documented `get_session_auth_hash()` now crash on a stale session.
2. `cycle_key()` can log out users whose sessions the fallback has just validated.

**Reviewed ref:** `review-head` at `2396933ca99c6bfb53bda9e53968760316646e01`, against merge base `9b224579875e30203d079cc2fee83b116d98eb78`. The checkout was clean and on this ref before and after the test run.

## Findings

### Required

#### 1. `django/contrib/auth/__init__.py:213-216`: user models without `get_session_auth_fallback_hash()` now raise `AttributeError` (regression)

The outer guard only checks for `get_session_auth_hash`, but this branch calls `user.get_session_auth_fallback_hash()` unconditionally. `docs/topics/auth/default.txt` explicitly supports user models that don't inherit from `AbstractBaseUser` and implement their own `get_session_auth_hash()`. Those models don't have the new method.

For them, any hash mismatch, such as another session after a password change, used to flush the session and return `AnonymousUser`. It now raises. This happens even when `SECRET_KEY_FALLBACKS` is empty. Because the exception comes before `flush()`, the stale session survives, so every later request that evaluates `request.user` fails too. This is also slated for a 4.1.8 bugfix release, where a new mandatory method is not expected.

**Suggested fix:** treat the method as optional, and add a test with a user class that defines only `get_session_auth_hash()`:

```python
if (
    session_hash
    and hasattr(user, "get_session_auth_fallback_hash")
    and any(...)
):
```

#### 2. `django/contrib/auth/__init__.py:217`: `cycle_key()` can log out the user the fallback just validated (incomplete fix)

With the server-side backends (db, cache, cached_db, file), `cycle_key()` immediately creates an empty session under a new key and deletes the old one. The data and new cookie only follow in `SessionMiddleware.process_response()`. Since `get_user()` runs on ordinary requests, this loses sessions in two cases:

- **Parallel requests (several tabs, XHR polling):** request A cycles the key. Request B, sent with the old cookie, then loads an empty session and gets `AnonymousUser`. The middleware also deletes the session cookie on B's response, so if B finishes after A, the browser loses A's new cookie.
- **5xx responses:** the middleware skips both the save and `set_cookie()` when the status is 500 or above. The old session is already gone and the browser never receives the new key, so the user is logged out and their session data is lost.

Before this PR, rotation logged out everyone, so this is still an improvement, but it leaves intermittent logouts in the scenario being fixed. Session keys on these backends are random and not derived from `SECRET_KEY`, so changing the secret gives no reason to replace them.

**Suggested fix:** drop `request.session.cycle_key()` and keep the `HASH_SESSION_KEY` assignment, which already marks the session as modified. A skipped save is then simply retried on the next request. `test_get_user_fallback_secret` should assert that the session key is unchanged and the stored hash is updated. If cycling is intentional, please document why it is worth these logouts.

### Optional

#### 3. **Optional:** `docs/topics/auth/customizing.txt:725-730`: say that overriding `get_session_auth_hash()` requires overriding the fallback method too

`get_session_auth_fallback_hash()` calls the private `_get_session_auth_hash()`, so it ignores a subclass's override of the public method. A model that adds extra state to its hash will yield fallback hashes that never match, and its sessions will still be flushed on key rotation, with no error to explain why. That is no worse than before, but the docs and release note read as if rotation now works for everyone.

**Suggested fix:** add a sentence such as "If you override `get_session_auth_hash()`, also override this method so that it yields the equivalent hash for each key in `SECRET_KEY_FALLBACKS`."

#### 4. **Optional:** `tests/auth_tests/test_basic.py:143-164`: add a case where the fallback must reject the session

The new test only covers a matching fallback. The existing password-change tests run with no fallbacks configured, so they never enter the comparison loop. From reading the tests, replacing the fallback comparison with `True` would leave them green, although it would keep sessions alive after a password change.

**Suggested fix:** with `SECRET_KEY_FALLBACKS` set, change the user's password and assert that `get_user()` returns `AnonymousUser` and the session is flushed. Putting a non-matching key ahead of the matching one in the positive test would also cover iteration.

#### 5. **Optional:** `django/contrib/auth/__init__.py:106-116`: `login()` still ignores fallback keys (pre-existing)

`login()` compares the stored hash with the current key only. After a rotation, if a user with an old session submits the login form before anything evaluates `request.user`, `login()` treats the session as belonging to someone else and flushes its data. The default `LoginView` doesn't evaluate `request.user` itself. The user still ends up logged in, and the PR doesn't make this worse, so it could be a follow-up.

**Suggested fix:** move the "does this hash verify against the current or fallback keys" check into a small helper used by both `get_user()` and `login()`.

### Nits

#### 6. **Nit:** `django/contrib/auth/__init__.py:202-213`: `session_hash` is tested twice

The missing-hash case sets `session_hash_verified = False`, enters the "not verified" branch, and is then excluded again by `if session_hash and any(...)`. The reader also has to work out that `session_auth_hash` is always bound on line 218. Handling the missing hash once, up front, would remove both.

#### 7. **Nit:** Commit message: "when rotation secret keys" should be "when rotating secret keys"

The release note already has the correct wording.

## Five-axis summary

| Axis | Assessment |
| --- | --- |
| Correctness | The main path works, and the hash upgrade lets the old key be retired later. See findings 1 and 2. |
| Readability | Clear overall, with one redundant condition (finding 6). |
| Architecture | Keeping hash generation on the user model fits the existing design. The new method needs to be optional, or documented as part of the contract (findings 1 and 3). |
| Security | No vulnerability found. Fallback hashes still cover the current password hash, so a password change still invalidates sessions, and comparisons are constant-time. That rejection path has no test (finding 4). |
| Performance | No concern. The extra HMACs are computed lazily, only on a mismatch, with at most one per fallback key. |

The change is small (69 additions, 7 deletions) and focused. It adds no dependencies and leaves no dead code.

## Verification

- **Tests:** `auth_tests sessions_tests signing check_framework test_client_regress` with `--settings=test_sqlite` passed: 1,303 run, 13 skipped, 1 expected failure.
- **Findings 1, 2, 3 and 5:** established by tracing the code, not reproduced by running it. The execution allowance covers only the existing Django tests.
- **Condition inversion experiment:** not performed, because the task doesn't explicitly permit testing a modified copy. Finding 4 is therefore based on reading the tests.
- **Not checked:** the docs build, and databases other than SQLite.

## Merge recommendation

- [ ] **Approve**: ready to merge
- [x] **Request changes**: address findings 1 and 2. The rest are optional.
