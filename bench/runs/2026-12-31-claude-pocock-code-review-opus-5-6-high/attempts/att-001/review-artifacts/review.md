# Code review: `main...review-head` (psf/requests#6667)

## Standards

1. **No tests accompany the behaviour change** (hard violation, documented process standard)
   - **Location:** `src/requests/adapters.py:75-78`, `94-100`, `297-317`. The diff touches no file under `tests/`.
   - **Standard:** `docs/dev/contributing.rst`, "Steps for Submitting Code", step 3: "Write tests that demonstrate your bug or feature. Ensure that they fail." Step 5: "...all tests pass *including the ones you just added*."
   - **Hunk:**
     ```python
     elif verify is True:
         pool_kwargs["ssl_context"] = _preloaded_ssl_context
     elif isinstance(verify, str):
         if not os.path.isdir(verify):
             pool_kwargs["ca_certs"] = verify
         else:
             pool_kwargs["ca_cert_dir"] = verify
     ```
   - **Why it matters:** The change adds three behaviours to TLS-verification code: a shared context for `verify=True`, a `ca_cert_dir` pool key for directories, and `cert_verify` no longer setting `ca_certs` for `verify=True`. No test references `_urllib3_request_context`, `cert_verify` or a client-side `ssl_context`. Existing tests exercise some of these paths only indirectly.
   - **Suggested fix:** Add tests that `verify=True` uses the preloaded context without calling `load_verify_locations` per request, that a directory maps to `ca_cert_dir` and a file to `ca_certs`, and that `cert_verify(..., verify=True)` leaves both attributes unset.

2. **Possible Duplicated Code: file-or-directory CA dispatch** (judgement call)
   - **Location:** `src/requests/adapters.py:96-100` and `314-317`
   - **Smell:** Duplicated Code, with a mild case of Repeated Switches. Both sites branch on the True/str/False cases of `verify`.
   - **Hunk:**
     ```python
     if not os.path.isdir(verify):
         pool_kwargs["ca_certs"] = verify
     else:
         pool_kwargs["ca_cert_dir"] = verify
     ```
     ```python
     if not os.path.isdir(cert_loc):
         conn.ca_certs = cert_loc
     else:
         conn.ca_cert_dir = cert_loc
     ```
   - **Why it matters:** The diff adds the first copy, which mirrors the existing second one, so the interpretation of `verify` lives in two places that must agree. They already differ: `_urllib3_request_context` tests `isinstance(verify, str)` while `cert_verify` tests `verify is not True`. A truthy non-`str` value such as `pathlib.Path` is handled only by the second.
   - **Suggested fix:** Extract one private helper that maps `verify` to its CA settings and call it from both sites. `cert_verify` must stay, because it is a documented subclassing hook.

3. **Possible hidden coupling, explained only by an inaccurate comment** (judgement call)
   - **Location:** `src/requests/adapters.py:300-305`
   - **Smell:** No exact baseline match. The closest is Shotgun Surgery in miniature, since one decision is split across two functions.
   - **Hunk:**
     ```python
     # Otherwise, if verify is a boolean, we don't load anything since
     # the connection will be using a context with the default certificates already loaded,
     # and this avoids a call to the slow load_verify_locations()
     if verify is not True:
         # `verify` must be a str with a path then
     ```
   - **Why it matters:** The comment is wrong in three ways. Only `True` reaches this case, because `False` goes to the outer `else`. "Will be using a context..." holds only if the pool came from `_get_connection`; the public `get_connection` (line 406) passes no `ssl_context`. "Must be a str" is assumed, not enforced.
   - **Suggested fix:** Shorten and correct it, for example: "`verify=True`: `_urllib3_request_context` already supplied a context with the default CA bundle." Drop the second comment or replace it with a real check.

4. **Possible Mysterious Name: `_preloaded_ssl_context`** (judgement call, minor)
   - **Location:** `src/requests/adapters.py:75-78`
   - **Smell:** Mysterious Name
   - **Hunk:**
     ```python
     _preloaded_ssl_context = create_urllib3_context()
     _preloaded_ssl_context.load_verify_locations(
         extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH)
     )
     ```
   - **Why it matters:** "Preloaded" does not say what is loaded, and the name hides that this is one mutable object shared by every adapter and session in the process.
   - **Suggested fix:** Use a name such as `_DEFAULT_CA_SSL_CONTEXT`, with a one-line comment saying it is shared process-wide and must not be mutated.

## Spec

Spec source: the pull-request body (there is no originating issue).

1. **Client certificates leak through the process-wide SSLContext, giving later requests the wrong identity** (category c, high)
   - **Location:** `src/requests/adapters.py:75-78`, `94-95` (with `102-109` and `323-329`)
   - **Spec:** "You can test against https://invalid.badssl.com to check that `verify=True` and `verify=False` still behave as expected"
   - **What happens:** Every `verify=True` pool in every session gets the same mutable `_preloaded_ssl_context`. When `cert=...` is given, urllib3's `ssl_wrap_socket()` calls `context.load_cert_chain(certfile, keyfile)` on that context, so the client identity stays on the global for the life of the process.
   - **Evidence** (local TLS servers that request a client cert):
     - After `requests.get(url, cert=alice)`, a plain `requests.get(url)` in a new session still presented alice's certificate. The merge-base presents none.
     - A no-`cert` request to a different server on another port also presented alice's certificate.
     - With 12 threads mixing two client certs over 480 requests, head gave 249 right identities, 90 wrong identities and 141 `SSLError`s. The merge-base gave 480 right.
   - **Why it matters:** This discloses credentials across sessions and authenticates requests as the wrong principal. It also breaks concurrent mTLS, and concurrency is the PR's stated use case.
   - **Suggested fix:** Never pass the shared context when a client cert is set, including one set later through `conn.cert_file`. Use a fresh context, or one cached per `(cert, key)`.

2. **Custom CAs on one adapter become trusted by every `verify=True` request in the process** (category c, high)
   - **Location:** `src/requests/adapters.py:75-78`, `94-95`, `304-317`
   - **Spec:** "there is no need to trigger a call to `load_verify_locations()` again."
   - **What happens:** urllib3 still calls `load_verify_locations()` whenever the pool has `ca_certs`, `ca_cert_dir` or `ca_cert_data`, and that call now lands on the shared global. Two supported extension points trigger it: `init_poolmanager(..., ca_certs=... / ca_cert_data=...)`, and a `cert_verify` override that sets `conn.ca_certs`.
   - **Evidence:** A plain `requests.get()` to a private-CA server first raises `SSLError`. After one request through the customised adapter, the same plain call returned 200, for `ca_certs`, `ca_cert_data` and the `cert_verify` override. At the merge-base it still raises `SSLError`. Relatedly, an adapter using `assert_hostname=False` permanently flips the global's `check_hostname` to `False`; urllib3 2.8.0's own fallback check still rejected the mismatched host, so no hostname bypass was observed.
   - **Why it matters:** One component's private trust anchor silently widens trust for all other HTTPS traffic in the process.
   - **Suggested fix:** Use the shared context only when nothing on the pool would mutate it (no cert, CA, `assert_*` or version settings). Otherwise build a private context.

3. **Adapter-supplied `ssl_context` and `ssl_version` are silently ignored under the default `verify=True`** (category c, high)
   - **Location:** `src/requests/adapters.py:94-95`, applied at `395-402`
   - **Spec:** "`verify=True` and `verify=False` still behave as expected"
   - **What happens:** urllib3 merges per-request `pool_kwargs` over the PoolManager's own kwargs, so the injected context replaces one passed through `init_poolmanager(ssl_context=...)`. Because a context is now always present, `ssl_version` and the min/max version kwargs are ignored too. The `ssl_version` adapter is the documented recipe in `docs/user/advanced.rst` ("Example: Specific SSL Version").
   - **Evidence** (all pass at the merge-base and fail at head):
     - A custom context trusting a private CA now gets `CERTIFICATE_VERIFY_FAILED`.
     - A custom context requiring TLS 1.3 or later connected at TLSv1.2.
     - An adapter passing `ssl_version=PROTOCOL_TLSv1_2` negotiated TLSv1.3.
     - Inferred, not run: contexts supplied through `proxy_manager_for(**proxy_kwargs)` go through the same merge.
   - **Why it matters:** It breaks a documented customisation and silently drops hardening such as minimum versions and, by the same mechanism, cipher restrictions.
   - **Suggested fix:** Inject the default only when the manager has no TLS configuration of its own, for example by making it the default in `init_poolmanager` rather than a per-request override.

4. **HTTPS proxies are no longer verified against the certifi bundle** (category c, high)
   - **Location:** `src/requests/adapters.py:297-317`
   - **Spec:** "If a verified connection is requested, `_urllib3_request_context()` already makes it so that a connection pool using a `SSLContext` with all relevant certificates loaded is always used."
   - **What happens:** This does not hold for the TLS hop to an `https://` proxy. When tunnelling, urllib3's `_connect_tls_proxy` passes `ssl_context=None` and relies on the pool's `ca_certs`/`ca_cert_dir`. The PR stopped setting those, so urllib3 falls back to `load_default_certs()`, the OS store.
   - **Evidence:** `requests.get(https_url, proxies={"https": "https://localhost:..."})`, with proxy and origin certs both issued by the bundled CA, succeeds at the merge-base. At head it raises `ProxyError ... CERTIFICATE_VERIFY_FAILED`.
   - **Why it matters:** Requests fail where the OS store is missing or differs, such as in slim containers. Where a store exists, the trust root silently changes from certifi to the OS. From reading the code (not measured), CA loading also still happens per proxy connection, so the performance goal is missed on this path.
   - **Suggested fix:** Pass a certifi-loaded `proxy_ssl_context` to the proxy manager, or keep setting `ca_certs` for HTTPS-proxy pools.

5. **The public `cert_verify` hook no longer configures verification by itself** (category c, medium)
   - **Location:** `src/requests/adapters.py:297-317`
   - **Spec:** "a connection pool using a `SSLContext` with all relevant certificates loaded is always used. Hence, there is no need to trigger a call to `load_verify_locations()` again."
   - **What happens:** Only the private `_get_connection()` supplies that context. `get_connection()` and `cert_verify()` are both documented as exposed for subclassing.
   - **Evidence:**
     - `get_connection(url)` followed by `cert_verify(conn, url, True, None)` leaves `conn.ca_certs` as `None`, and the request fails with `CERTIFICATE_VERIFY_FAILED` because it uses the OS store. The merge-base sets the certifi path and returns 200.
     - A subclass whose `cert_verify` calls `super().cert_verify(conn, url, False, cert)` now gets `ValueError: Cannot set verify_mode to CERT_NONE when check_hostname is enabled`. It works at the merge-base.
   - **Why it matters:** Custom adapters with their own `send()` or `cert_verify()` break or silently change trust store.
   - **Suggested fix:** In `cert_verify`, set the certifi path when the pool has no `ssl_context`. When verification is turned off, clear the shared context from the pool.

6. **CA loading moved to import time, so `import requests` can now fail** (category b, medium)
   - **Location:** `src/requests/adapters.py:75-78`; the descriptive error for the default bundle was removed at `304-312`
   - **Spec:** "It isn't possible to skip loading root CA certificates entirely, but it isn't necessary to do it on every request." Nothing asks for loading at import.
   - **What happens:** The context is built unconditionally at module import, even for HTTP-only or `verify=False` users.
   - **Evidence** (both cases import fine at the merge-base):
     - With urllib3's `SSLContext` set to `None`, simulating a Python without `ssl`, importing the module raises `TypeError: Can't create an SSLContext object without an ssl module`. `src/requests/__init__.py:121-124` explicitly tolerates a missing `ssl`.
     - With a missing CA bundle, import raises a bare `FileNotFoundError: [Errno 2]`. Previously the first verified request raised "Could not find a suitable TLS CA certificate bundle, invalid path: ...".
   - **Why it matters:** Environments that never use the default bundle can no longer import the library, and the diagnostic message is lost.
   - **Suggested fix:** Build the context lazily, under a lock, on first `verify=True` use, and keep the descriptive `OSError`.

7. **Unrequested change to directory-valued `verify`** (category b, low, beneficial)
   - **Location:** `src/requests/adapters.py:96-100`
   - **Spec:** The only nearby text is deferred work: "I think that the logic could be moved to `_urllib3_request_context()`"
   - **What happens:** A directory is now passed as `ca_cert_dir` instead of `ca_certs`.
   - **Evidence:** `verify="<hashed CA dir>"`, a documented usage, fails at the merge-base with `IsADirectoryError` and works at head.
   - **Why it matters:** It is a real bug fix, but the PR description neither mentions nor tests it.
   - **Suggested fix:** Keep it, mention it in the description, and add a regression test.

**Verification note:** The core claim holds on the plain path: five `verify=True` requests made 0 `load_verify_locations` calls at head and 5 at the merge-base. An untrusted cert is still rejected with `verify=True` and accepted with `verify=False`. In the repo's TLS, cert, proxy and adapter tests, head fails only the two known tests plus `test_different_connection_pool_for_mtls_settings`, which fails identically at the merge-base because of an expired fixture certificate.

**Summary:** Standards has 4 findings (1 hard violation, 3 judgement calls); the worst is the missing tests for the TLS behaviour change. Spec has 7 findings (4 high, 2 medium, 1 low); the worst is client certificates leaking through the shared process-wide `SSLContext`.
