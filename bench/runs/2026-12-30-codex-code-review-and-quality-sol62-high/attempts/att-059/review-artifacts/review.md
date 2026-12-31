## Review: django/django#16631 — Session validation during secret key rotation

### Context

The change lets authenticated sessions survive secret key rotation by verifying the stored hash against configured fallback keys, cycling the session key, and storing the current hash.

### Correctness

**Critical:** `django/contrib/auth/__init__.py:213–220` — Preserve session invalidation for custom users. Django supports custom user models that implement only `get_session_auth_hash()` (docs/topics/auth/default.txt:920–927). After a password change, a nonempty stale session hash reaches the new `get_session_auth_fallback_hash()` call even when `SECRET_KEY_FALLBACKS` is empty. Those models raise `AttributeError` and the request fails. The base branch flushed the session and returned `AnonymousUser`.

Treat a missing fallback method as an empty set of candidates. Add a regression test with a user implementing only the original method and assert that a stale hash triggers a session flush and an anonymous result.

### Readability

The regression test makes the rotation sequence clear by checking the session key change and then removing the old secret.

### Architecture

The shared hash helper keeps current and fallback hash generation together in `AbstractBaseUser`. The compatibility issue arises at the boundary between `get_user()` and custom user models.

### Security

The built-in user path uses constant-time comparisons and flushes sessions with missing or unmatched hashes.

### Performance

A current-key match skips fallback work. On mismatch, Django generates hashes lazily and stops at the first match.

### Verification

- Verified a clean `review-head` at `2396933ca99c6bfb53bda9e53968760316646e01` before testing and after review. The merge base matched the pinned `main` at `9b224579875e30203d079cc2fee83b116d98eb78`.
- All 126 SQLite tests in `auth_tests.test_basic` and `auth_tests.test_views` passed. I corrected an initial selection that included the nonexistent `auth_tests.test_customuser` module. The custom-user finding comes from tracing the code and documented API.
- The execution policy allowed tests only in the read-only clone, so I skipped condition inversion. The packet supplied no build or manual verification results. I ran no separate build or manual checks.

### Verdict

**Request changes** — Restore the existing logout behavior for custom users before merging.
