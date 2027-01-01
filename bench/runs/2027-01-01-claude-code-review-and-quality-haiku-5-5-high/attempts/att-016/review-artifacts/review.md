# Code review: django/django#16631 — Fixed #34384 -- Fixed session validation when rotation secret keys.

**Reviewed ref:** `2396933ca99c6bfb53bda9e53968760316646e01` (`review-head`, the PR head). The checkout was clean (`git status --short` empty) before and after the review. Range: `main...review-head`, merge base `9b224579875e30203d079cc2fee83b116d98eb78`.

## Summary

The change makes `get_user()` fall back to `SECRET_KEY_FALLBACKS` when the session hash fails under the current secret. On a match, the session is re-keyed with `cycle_key()` and its stored hash is updated to the current secret. The approach is sound and the main path is correct. One narrow regression needs a fix before merge.

## Findings

**Required** · `django/contrib/auth/__init__.py:213-216`
`user.get_session_auth_fallback_hash()` is now called on every session-hash mismatch, even when `SECRET_KEY_FALLBACKS` is empty. A user object that defines `get_session_auth_hash()` without inheriting `AbstractBaseUser` passes the `hasattr` check on line 200 but has no `get_session_auth_fallback_hash()`, so this call raises `AttributeError`. Before this change the stale session was flushed. Now every request that carries it returns a 500, for example after a password change. This is a regression introduced here. I checked it by reading the code path, not by executing it. Suggested fix: guard with `hasattr(user, "get_session_auth_fallback_hash")`, matching the existing `hasattr(user, "get_session_auth_hash")` check on line 200.

**Optional** · `django/contrib/auth/base_user.py:142-143`
The fallback hashes come from the base `_get_session_auth_hash()`, which ignores any subclass override of `get_session_auth_hash()`. A model that customizes its session hash therefore never matches its fallback, and sessions under a rotated key are flushed. That matches the behavior before this change, so it is not a regression. The new docs do not mention the limitation. Consider documenting it in `docs/topics/auth/customizing.txt`, or noting that such subclasses must override `get_session_auth_fallback_hash()` as well.

**Optional** · `tests/auth_tests/test_basic.py:143`
The new test covers one fallback match and the re-hash. It does not cover (a) fallbacks configured but none matching, which should still flush and return an anonymous user, or (b) a match on a later entry in a `SECRET_KEY_FALLBACKS` list with several items. The final block verifies the re-hash indirectly, since it would fail without the update. Asserting `request.session[HASH_SESSION_KEY] == user.get_session_auth_hash()` would pin it directly. These gaps come from reading; I did not run a mutation (see Limitations).

**Nit** · `django/contrib/auth/__init__.py:205-218`
`session_auth_hash` is bound only in the `else` branch (line 205) and read in the fallback branch (line 218). That is safe, because the fallback branch requires a truthy `session_hash`, but the dependency is implicit. Compute `session_auth_hash = user.get_session_auth_hash()` once before the check and keep the one-line `session_hash_verified = session_hash and constant_time_compare(session_hash, session_auth_hash)`. The `session_hash and` guard is still needed, because `constant_time_compare` does not accept `None`.

FYI: the commit subject reads "when rotation secret keys". "when rotating secret keys" would read better. This is not a finding.

## Axes

- **Correctness:** One Required item (above). The main path is correct. A matching fallback re-keys the session and stores the current hash. A non-matching or empty hash still flushes. An empty `session_hash` short-circuits before the fallback runs.
- **Readability & simplicity:** Clear overall. The nit above is the only item.
- **Architecture:** Good. The logic sits in `AbstractBaseUser` next to the existing hash method and reuses `salted_hmac`'s existing `secret` parameter. No new abstraction or duplication. The new public method is documented in `customizing.txt`.
- **Security:** No new exposure found. The fallback is used only while `SECRET_KEY_FALLBACKS` is configured, compares with `constant_time_compare`, and re-keys the session on use. Sessions under an old key remain valid only while that key is still listed as a fallback.
- **Performance:** One extra HMAC per configured fallback, computed only on mismatch. Negligible.
- **Verification:** Docs (`auth.txt`, `customizing.txt`, the 4.1.8 release note) match the behavior.

## Verification

- `auth_tests.test_basic`: 13 tests, OK.
- `auth_tests` (full): 607 tests, OK (10 skipped), run with `--parallel 1`. My first full run's summary line was cut off by my output filter, so only the second run is counted.
- The clone was unchanged after the runs. `git status --short` was empty and `HEAD` matched `2396933c…` throughout. `PYTHONDONTWRITEBYTECODE=1` was set.

## Limitations

- The condition-inversion experiment was not run. The task permits test runs from the clone root but does not explicitly permit a disposable copy in the work directory, so nothing was mutated. The test-gap findings come from reading the code.
- Finding 1 is from reading the code path. `any()` evaluates the generator's first iterable eagerly, so the attribute lookup happens at the mismatch. I did not execute a duck-typed user object.
- Single-reviewer pass. No sub-agents were started.

## Merge recommendation

**Request changes.** Finding 1 is a narrow but real regression and is a small fix, so it should land before merge. Findings 2–4 are optional. Otherwise the change does what it claims.
