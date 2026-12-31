# Code review: `main...review-head` (psf/requests#6667)

## Standards

Based on reading the code; no tests or linters were run for this axis. Formatting is left to pre-commit.

### Documented standards

**S1. `src/requests/adapters.py:75-78, 94-100, 297-317` — hard violation: no tests**
- **Standard:** `docs/dev/contributing.rst`, "Steps for Submitting Code". Step 3: "Write tests that demonstrate your bug or feature. Ensure that they fail." Step 5: confirm "all tests pass *including the ones you just added*".
- **Evidence:** the diff touches only `adapters.py`, and nothing in `tests/` mentions `_preloaded_ssl_context`, `ca_cert_dir`, `ca_certs` or `cert_verify`.
- **Why it matters:** three new behaviours have no direct test: `verify=True` using the shared context, `cert_verify` no longer setting `conn.ca_certs` for `verify=True`, and a directory passed as `verify` becoming `ca_cert_dir` in the pool kwargs.
- **Fix:** test `_urllib3_request_context` with `True`, `False`, a file and a directory. Also test `cert_verify(verify=True)`, and `verify=True` combined with `cert=`.

**S2. `src/requests/adapters.py:94-95` — judgement call: breaks an example in the project's own docs**
- **Source:** `docs/user/advanced.rst`, "Example: Specific SSL Version". It tells users to subclass `HTTPAdapter` and pass `ssl_version=` to `PoolManager` in `init_poolmanager`. This is user documentation, not a style rule.
  ```python
  elif verify is True:
      pool_kwargs["ssl_context"] = _preloaded_ssl_context
  ```
- **Why it matters:** urllib3 only uses `ssl_version` when it builds the context itself. A context is now always supplied for the default `verify=True`, so the documented setting is silently ignored. The docs were not updated.
- **Fix:** inject the shared context only when the pool manager has no TLS settings of its own. Otherwise, update the docs and call out the change.

**S3. `HISTORY.md:4-7` — judgement call: no changelog entry**
- **Source:** the `dev` section template, `- \[Short description of non-trivial change.\]`. No document requires an entry per change, and recent history shows release commits filling this file in, so this is not a hard violation.
- **Why it matters:** CA loading moves to import time and custom adapters behave differently, which is not trivial.
- **Fix:** add a line under `dev`, or leave it to the release manager.

**S4. `src/requests/adapters.py:75` — judgement call: conflicts with a convention stated in code**
- **Source:** `src/requests/__init__.py:117-124` handles the case where "the 'ssl' library isn't available" by setting `ssl = None` and continuing.
  ```python
  _preloaded_ssl_context = create_urllib3_context()
  ```
- **Why it matters:** without `ssl`, urllib3 raises `TypeError` here. Because this runs at module level, `import requests` fails even for HTTP-only use.
- **Fix:** build the context lazily, or guard it and fall back to the old path.

### Baseline smells (all judgement calls)

**S5. `src/requests/adapters.py:96-100` and `314-317` — judgement call: possible Duplicated Code / Repeated Switches**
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
- **Why it matters:** the diff adds a second copy of the file-or-directory branch. Both functions also branch separately on `False` / `True` / path, and they already disagree: `verify=None` gives `CERT_REQUIRED` in the first and `CERT_NONE` in the second. That mismatch predates the diff, but it shows how the copies drift.
- **Fix:** extract one helper that maps `verify` to TLS settings, and use it in both places.

**S6. `src/requests/adapters.py:300-306` — judgement call: possible Mysterious Name (weak), plus an inaccurate comment**
  ```python
  # Otherwise, if verify is a boolean, we don't load anything since
  # the connection will be using a context with the default certificates already loaded,
  ...
  if verify is not True:
      # `verify` must be a str with a path then
      cert_loc = verify
  ```
- **Why it matters:** `cert_loc` is now just another name for `verify`. "If verify is a boolean" really means `True`, since `False` goes to the `else` branch. The claim about the connection's context depends on `_get_connection` having set it, which `cert_verify` neither checks nor says.
- **Fix:** drop the alias, say "`verify is True`", and state the dependency on `_get_connection`.

## Spec

The spec is the pull-request title and body; there is no originating issue.

The stated goal is met: `load_verify_locations()` calls during 30 concurrent `verify=True` requests drop from 30 on `main` to 0 at head. However, sharing one mutable `SSLContext` and removing the per-connection CA settings introduces several regressions, two of them security-relevant.

"Demonstrated" means identical scripts were run against `main` and head with urllib3 2.8.0, Python 3.13 and local TLS servers. Behaviour on urllib3 1.x, which the project also supports, was not run.

### (a) Missing or partial requirements

None. The spec's last paragraph, about moving the `ca_certs` logic so custom bundles are cached too, is an open suggestion rather than a requirement. `verify="<path>"` still reloads its CAs on every connection.

### (b) Behaviour not asked for

**B1. `src/requests/adapters.py:75-78` — importing `requests` now needs a readable CA bundle and a working `ssl` module**
- **Spec:** "it isn't necessary to do it on every request". It does not ask for loading at import time.
- **What it does:** the context is built and the bundle loaded at import, even for users who only use HTTP, `verify=False` or their own bundle.
- **Failure (demonstrated):**

  | Condition | `main` | head |
  |---|---|---|
  | `certifi.where()` points to a missing file | import works, HTTP GET returns 200 | `import requests` raises `FileNotFoundError` |
  | Python without `ssl` | import works, HTTP GET returns 200 | `import requests` raises `TypeError: Can't create an SSLContext object without an ssl module` |

- The "Could not find a suitable TLS CA certificate bundle" error is also gone for the default bundle.
- **Fix:** build the context lazily, under a lock, on the first HTTPS `verify=True` request, and keep the old `OSError`.

**B2. `src/requests/adapters.py:96-100` — `verify=<directory>` changed behaviour (beneficial, but not mentioned)**
- **Spec:** only the `verify=True` path is discussed: "If a verified connection is requested…".
- **What it does:** directories now go to `ca_cert_dir` instead of `ca_certs`. A hashed CA directory failed with `IsADirectoryError` on `main` and returns 200 at head (demonstrated).
- **Fix:** keep it, but state it in the PR and add a test.

### (c) Looks implemented, but wrong

**C1. `src/requests/adapters.py:94-95` (with `102-109`, `323-329`) — client certificates leak across sessions and hosts (security)**
- **Spec:** "a connection pool using a `SSLContext` with all relevant certificates loaded is always used", and `verify=True` should "still behave as expected".
- **What it does:** urllib3's `ssl_wrap_socket()` calls `context.load_cert_chain(certfile, keyfile)` on whatever context it is given. That is now the process-wide global, so the client identity stays on it.
- **Failure (demonstrated):** call `requests.get(A, cert="client.pem")`, then `requests.get(A2)` in a new session with no `cert`. Server A2 receives the client certificate at head, but not on `main`.
- By reasoning, concurrent requests using different `cert=` values can also present the wrong identity.
- **Fix:** never pass the shared context when `cert` is set. Use a separate context for that case, for example one cached per cert/key pair.

**C2. `src/requests/adapters.py:94-95` — adapters that configure TLS through `init_poolmanager` are silently overridden**
- **Spec:** "`verify=True` and `verify=False` still behave as expected".
- **What it does:** `PoolManager._merge_pool_kwargs` lets per-request kwargs win, so the global replaces a user's `ssl_context`. urllib3 also ignores `ssl_version`, `ssl_minimum_version` and `ssl_maximum_version` once a context is supplied.
- **Failures (demonstrated):**

  | Adapter setting | `main` | head |
  |---|---|---|
  | Custom `ssl_context` trusting a private CA | 200 | `CERTIFICATE_VERIFY_FAILED` |
  | Custom `ssl_context` with max TLS 1.2 | TLS 1.2 | TLS 1.3 |
  | `ssl_version=PROTOCOL_TLSv1_2` | TLS 1.2 | TLS 1.3 |
  | `ssl_maximum_version=TLSv1_2` | TLS 1.2 | TLS 1.3 |

- By reasoning, custom ciphers and client certificates preloaded into a context are dropped too.
- **Fix:** inject the shared context only when the pool manager has no TLS settings of its own. Otherwise keep the `main` behaviour.

**C3. `src/requests/adapters.py:94-95` (with `319`) — `http://` URLs through an `https://` proxy now crash**
- **Spec:** "`verify=True` and `verify=False` still behave as expected".
- **What it does:** the pool to the proxy gets the shared context, then `cert_verify` sets `CERT_NONE` because the URL is not HTTPS. urllib3 then sets `context.verify_mode = CERT_NONE` on a context with `check_hostname=True`.
- **Failure (demonstrated):** `requests.get("http://example.test/", proxies={"http": "https://localhost:PORT"})` returns 200 on `main`. At head it raises `ValueError: Cannot set verify_mode to CERT_NONE when check_hostname is enabled.`
- **Fix:** add the shared context only when the request scheme is `https`.

**C4. `src/requests/adapters.py:75-78, 94-95` — certificate verification can be switched off for unrelated requests (security)**
- **Spec:** "It isn't possible to skip loading root CA certificates entirely", and `verify=True` should "still behave as expected".
- **What it does:** urllib3 writes `check_hostname` and `verify_mode` to the shared context on each connection.
  - One adapter using `assert_hostname` (or, by reasoning, `assert_fingerprint`) permanently sets `check_hostname=False`.
  - After that, the C3 request no longer raises. It sets the global to `CERT_NONE`, which races with other threads' handshakes.
- **Failure (demonstrated under stress):** an `assert_hostname=False` adapter was used once, then six threads looped the C3 request. Head accepted 577 of 5,179 `verify=True` requests to a server with an untrusted certificate. `main` accepted 0 of 4,489.
- The run used `sys.setswitchinterval(1e-6)` to widen the race, so real-world frequency will be lower.
- **Fix:** the C2 and C3 fixes close the routes found here. The shared context must never reach a pool whose TLS settings differ from the default.

**C5. `src/requests/adapters.py:297-304` — HTTPS proxies are now verified against the OS trust store, not certifi**
- **Spec:** "Hence, there is no need to trigger a call to `load_verify_locations()` again."
- **What it does:** that premise fails for TLS-in-TLS. When tunnelling, urllib3's `_connect_tls_proxy` ignores the pool's `ssl_context` and relies on `ca_certs`/`ca_cert_dir`, which are no longer set. It falls back to `load_default_certs()`.
- **Failure (demonstrated):** an `https://` URL through an `https://` proxy whose CA is only in the certifi bundle returns 200 on `main`. At head it raises `ProxyError … CERTIFICATE_VERIFY_FAILED`.
- By reasoning, the reverse also holds: proxies trusted only by the OS store are now accepted.
- **Fix:** pass a certifi-loaded `proxy_ssl_context` to the proxy manager, or keep setting `ca_certs` when the proxy is HTTPS. Keep the proxy context separate from the shared one, to avoid C1 and C4.

**C6. `src/requests/adapters.py:297-304` — `cert_verify(verify=True)` no longer configures CAs on the connection it is given**
- **Spec:** "a connection pool using a `SSLContext` with all relevant certificates loaded is always used".
- **What it does:** this is only true for pools from `_get_connection()`. `get_connection()` and `cert_verify()` are both exposed for subclasses, and that pair now yields a pool with neither certifi nor the shared context.
- **Failure (demonstrated):** `get_connection(url)`, then `cert_verify(conn, url, True, None)`, then `urlopen` returns 200 on `main`. At head it fails with `CERTIFICATE_VERIFY_FAILED` when the CA is only in the certifi bundle.
- **Fix:** in `cert_verify`, set the default `ca_certs` unless the pool already carries the shared context.

### Existing tests

`tests/test_requests.py` and `tests/test_adapters.py` at head gave 323 passed and 5 failed. All five also fail on `main`. Two are the known certificate-fixture failures; the other three are `test_auth_is_stripped_on_http_downgrade`, `test_redirecting_to_bad_url[http://localhost:-1-InvalidURL]` and `test_different_connection_pool_for_mtls_settings`. The existing suite catches none of C1–C6.

## Summary

Standards: 6 findings (1 hard violation, 5 judgement calls), worst is S1, no tests for the new behaviour. Spec: 8 findings, worst is C1, a client certificate leaking to unrelated sessions and hosts through the shared context.
