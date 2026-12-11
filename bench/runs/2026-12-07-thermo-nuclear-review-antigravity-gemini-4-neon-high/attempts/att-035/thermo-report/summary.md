# Thermo Nuclear Review — `psf/requests#6667`

**Target:** `psf/requests#6667` (`8dd3b26bf59808de24fd654699f592abf6de581e..4089f3dc65f783beaa53cc032958ab625440d0ac`)  
**Changed file:** `src/requests/adapters.py` (+28 / −18)

---

## Findings

### 1. Shared `_preloaded_ssl_context` is mutated in-place by `urllib3`, leaking mTLS client credentials and poisoning global TLS trust and verification state

- **Priority:** Critical
- **Location:** `src/requests/adapters.py`, lines 75–78 and 94–110
- **Evidence:**
  At module import time, `src/requests/adapters.py:75-78` creates a single process-wide `ssl.SSLContext` instance (`_preloaded_ssl_context`). Whenever `verify is True`, `_urllib3_request_context()` (`src/requests/adapters.py:94-95`) injects `pool_kwargs["ssl_context"] = _preloaded_ssl_context` unconditionally — even when `client_cert` is provided (`src/requests/adapters.py:102-109`) or when an `HTTPAdapter` subclass configures additional TLS pool kwargs.

  `urllib3` mutates the passed `ssl_context` object directly during connection setup:
  1. **mTLS client certificate/key leakage (standard `requests` API, no subclassing required):** When a caller runs `requests.get(url, cert=(cert_file, key_file))` (or `cert=cert_file`) with the default `verify=True`, `pool_kwargs` contains both `ssl_context=_preloaded_ssl_context` and `cert_file`/`key_file`. During connection setup, `urllib3.util.ssl_.ssl_wrap_socket()` (`urllib3/util/ssl_.py:407, 429-433`) calls `context.load_cert_chain(certfile, keyfile)` directly on `_preloaded_ssl_context` prior to `wrap_socket()` (so the mutation persists even if the TLS handshake subsequently fails). This is even triggered by `tests/test_requests.py:2963` (`s.get(url, cert=cert)`).
  2. **Global CA trust-store poisoning:** Because `cert_verify()` (`src/requests/adapters.py:304-317`) no longer overwrites `conn.ca_certs` when `verify is True`, if any `HTTPAdapter` subclass configures `ca_certs`, `ca_cert_dir`, or `ca_cert_data` via `init_poolmanager()`, `proxy_manager_for()`, or `cert_verify()`, `urllib3.util.ssl_.ssl_wrap_socket()` (`urllib3/util/ssl_.py:413-415`) calls `_preloaded_ssl_context.load_verify_locations(ca_certs, ca_cert_dir, ca_cert_data)`.
  3. **Global `check_hostname` mutation:** If any `HTTPAdapter` subclass passes `assert_hostname` (such as `assert_hostname=False` or a custom hostname) or `assert_fingerprint` to `PoolManager`, `urllib3.connection._ssl_wrap_socket_and_match_hostname()` (`urllib3/connection.py:1045-1056`) sets `_preloaded_ssl_context.check_hostname = False` globally.
- **Failure / Vulnerability:**
  - **Cross-request / cross-session mTLS credential leakage:** After a single `verify=True` request with `cert=...`, every subsequent `verify=True` HTTPS request in the entire Python process — across unrelated `Session` instances and threads, even with `cert=None` — uses `_preloaded_ssl_context` with that client certificate and private key still loaded. Any third-party or attacker-controlled server sending a TLS `CertificateRequest` receives the leaked client certificate and a valid `CertificateVerify` signature created with the client private key.
  - **Credential confusion and concurrency race:** Concurrent or sequential requests using different `cert=` values overwrite each other's certificate chain on the shared `SSL_CTX`, causing wrong client identities to be sent to servers and mutating an active `SSL_CTX` across threads (which OpenSSL explicitly documents as unsafe while connections are in flight).
  - **Trust-store poisoning and broken CA pinning:** Custom/private CA bundles passed by a single adapter are permanently merged into `_preloaded_ssl_context`, causing all unrelated `verify=True` requests in the process to trust that private CA while also leaving `DEFAULT_CA_BUNDLE_PATH` trusted on the pinning adapter's connections.
  - **Persistent `check_hostname` downgrade:** Once `check_hostname` is cleared on `_preloaded_ssl_context`, OpenSSL-level hostname verification remains disabled on the shared context for the lifetime of the process (and allows `context.verify_mode = ssl.CERT_NONE` at `urllib3/connection.py:1042` to succeed instead of raising `ValueError`, opening a concurrent TOCTOU window where another thread's `verify=True` handshake can run with `CERT_NONE`).

### 2. Injecting `pool_kwargs["ssl_context"] = _preloaded_ssl_context` silently overwrites custom TLS settings configured on `HTTPAdapter` subclasses

- **Priority:** High
- **Location:** `src/requests/adapters.py`, lines 94–95
- **Evidence:**
  `HTTPAdapter.init_poolmanager()` (`src/requests/adapters.py:221-245`) and `HTTPAdapter.proxy_manager_for()` (`src/requests/adapters.py:247-283`) are the documented extension points for subclassing `HTTPAdapter` to pass custom `PoolManager`/`ProxyManager` TLS parameters (`ssl_context`, `ssl_version`, `ssl_minimum_version`, `ssl_maximum_version`), including Requests' own documented `Ssl3HttpAdapter` example (`docs/user/advanced.rst:1027-1033`).

  When `HTTPAdapter.send()` handles a default `verify=True` request:
  1. `_get_connection()` (`src/requests/adapters.py:383`) calls `_urllib3_request_context()`, which sets `pool_kwargs["ssl_context"] = _preloaded_ssl_context` (`src/requests/adapters.py:94-95`).
  2. `PoolManager.connection_from_host(**host_params, pool_kwargs=pool_kwargs)` (`src/requests/adapters.py:395-402`) calls `PoolManager._merge_pool_kwargs(pool_kwargs)` (`urllib3/poolmanager.py:390-410`), which copies `self.connection_pool_kw` and unconditionally overwrites `base_pool_kwargs["ssl_context"]` with `_preloaded_ssl_context`.
  3. In `urllib3/connection.py:1031-1040`, `ssl_version`, `ssl_minimum_version`, and `ssl_maximum_version` are only passed to `create_urllib3_context()` when `ssl_context is None`. Because `ssl_context` is now always `_preloaded_ssl_context`, those parameters are completely bypassed.
- **Failure / Vulnerability:**
  - Every `HTTPAdapter` subclass that configures a custom `ssl_context` in `init_poolmanager()` or `proxy_manager_for()` (for custom ciphers, custom trust stores such as `truststore.SSLContext`, in-memory client certificates, custom `verify_flags`, or custom TLS versions) has its `ssl_context` silently replaced by `_preloaded_ssl_context` on every `verify=True` request.
  - Every `HTTPAdapter` subclass passing `ssl_version`, `ssl_minimum_version`, or `ssl_maximum_version` (including the documented `Ssl3HttpAdapter`) has those settings silently ignored. For adapters enforcing stricter security baselines (e.g., `ssl_minimum_version=ssl.TLSVersion.TLSv1_3`, restricted cipher suites, or strict X.509/CRL flags), this causes a silent TLS security downgrade; for adapters configuring custom trust stores or legacy TLS interoperability, it breaks connectivity outright.

### 3. Plain `http://` requests through an `https://` proxy with `verify=True` crash with an unhandled `ValueError`

- **Priority:** High
- **Location:** `src/requests/adapters.py`, lines 94–95 and 297–321
- **Evidence:**
  Trace `requests.get("http://example.com", proxies={"http": "https://proxy.example:8443"})` with the default `verify=True`:
  1. `_urllib3_request_context()` (`src/requests/adapters.py:94-95`) sets `pool_kwargs["ssl_context"] = _preloaded_ssl_context` regardless of `scheme`. Because `_preloaded_ssl_context` was created via `create_urllib3_context()` with default `cert_reqs=CERT_REQUIRED`, `_preloaded_ssl_context.check_hostname` is `True` (`urllib3/util/ssl_.py:312-314`).
  2. `_get_connection()` (`src/requests/adapters.py:394-397`) calls `proxy_manager.connection_from_host(scheme="http", host="example.com", port=None, pool_kwargs=pool_kwargs)`. Because `scheme != "https"`, `ProxyManager.connection_from_host()` (`urllib3/poolmanager.py:635-642`) forwards the call with `self.proxy.scheme` (`"https"`), so `PoolManager._new_pool()` (`urllib3/poolmanager.py:277-281`) does not strip `SSL_KEYWORDS` and creates an `HTTPSConnectionPool` with `ssl_context=_preloaded_ssl_context`.
  3. `HTTPAdapter.send()` (`src/requests/adapters.py:536`) then calls `self.cert_verify(conn, "http://example.com", verify=True, cert=None)`. Because `request.url` starts with `"http"` rather than `"https"`, `cert_verify()` (`src/requests/adapters.py:297, 318-321`) enters the `else` branch and sets `conn.cert_reqs = "CERT_NONE"`.
  4. On `conn.urlopen()`, `HTTPSConnection.connect()` sees `self.proxy_is_forwarding == True` (`urllib3/connection.py:874-875`) and calls `_connect_tls_proxy()` (`urllib3/connection.py:964-991`), which passes `ssl_context=self.ssl_context` (`_preloaded_ssl_context`) and `cert_reqs="CERT_NONE"` to `_ssl_wrap_socket_and_match_hostname()`.
  5. `urllib3/connection.py:1042` executes `context.verify_mode = resolve_cert_reqs("CERT_NONE")` on `_preloaded_ssl_context` while `_preloaded_ssl_context.check_hostname` is `True`. Python's `ssl.SSLContext.verify_mode` setter raises `ValueError: Cannot set verify_mode to CERT_NONE when check_hostname is enabled.`
  6. `HTTPAdapter.send()` (`src/requests/adapters.py:578-615`) does not catch `ValueError`. Previously (`ssl_context=None`), `urllib3` created a fresh context via `create_urllib3_context(..., cert_reqs=ssl.CERT_NONE)`, which cleared `check_hostname = False` before setting `verify_mode = ssl.CERT_NONE` (`urllib3/util/ssl_.py:316-317`).
- **Failure / Vulnerability:**
  Any plain `http://` request sent through an `https://` proxy with the default `verify=True` crashes immediately with an unhandled `ValueError`.

### 4. Unconditional import-time `SSLContext` creation and CA loading crashes `import requests` in valid environments and breaks post-import TLS hooks and CA overrides

- **Priority:** High
- **Location:** `src/requests/adapters.py`, lines 75–78
- **Evidence:**
  `src/requests/__init__.py:174` imports `.sessions`, which imports `.adapters` at top level, so `src/requests/adapters.py:75-78` executes unconditionally on every `import requests`:
  ```python
  _preloaded_ssl_context = create_urllib3_context()
  _preloaded_ssl_context.load_verify_locations(
      extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH)
  )
  ```
  1. **Environments without the stdlib `ssl` module:** `src/requests/__init__.py:120-136` explicitly catches `ImportError` on `import ssl` so `requests` can still be imported for plain HTTP usage, and `urllib3/util/ssl_.py:56-103, 223-224` sets `SSLContext = None` and raises `TypeError("Can't create an SSLContext object without an ssl module")` in `create_urllib3_context()`. Calling `create_urllib3_context()` at import time breaks `import requests` with `TypeError`.
  2. **Directory, missing, or unreadable `DEFAULT_CA_BUNDLE_PATH`:** Before this PR, `cert_verify()` resolved `DEFAULT_CA_BUNDLE_PATH` lazily only on `verify=True` HTTPS requests, supported directory CA stores via `os.path.isdir()` -> `conn.ca_cert_dir` (supporting repackagers customizing `requests.certs.where()` per `src/requests/certs.py:10-12`), and raised a descriptive `OSError` at request time if missing. Passing `extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH)` positionally as `cafile` to `load_verify_locations()` at import time crashes `import requests` with `IsADirectoryError`/`ssl.SSLError` when `DEFAULT_CA_BUNDLE_PATH` is a directory, and crashes with `FileNotFoundError`/`PermissionError` when it is missing or unreadable — even if the application only uses `http://`, `verify=False`, `REQUESTS_CA_BUNDLE`, `CURL_CA_BUNDLE`, or `verify="/custom/bundle.pem"`. Additionally, in zipped distributions (PyInstaller/Pants/zipapp), `extract_zipped_paths()` now writes extracted files to `tempfile.gettempdir()` at import time even if no HTTPS request is ever made, failing in read-only or sandboxed import contexts.
  3. **Post-import TLS injection and runtime CA/keylog configuration:** `urllib3.contrib.pyopenssl.inject_into_urllib3()` (`urllib3/contrib/pyopenssl.py:22-35, 141-150`, documented to be callable any time before making requests) and `truststore.inject_into_ssl()` replace `urllib3.util.ssl_.SSLContext` / `ssl.SSLContext` after imports. Because `_preloaded_ssl_context` is already instantiated at `import requests` time, those post-import hooks are bypassed for all `verify=True` requests (and for `pyopenssl`, `IS_PYOPENSSL` becomes `True` while `_preloaded_ssl_context` remains a stdlib `ssl.SSLContext`). Likewise, monkeypatching `DEFAULT_CA_BUNDLE_PATH`, rotating the CA bundle file on disk in a long-running service, or setting `os.environ["SSLKEYLOGFILE"]` (`urllib3/util/ssl_.py:321-326`) after import no longer takes effect for `verify=True` requests.
- **Failure / Vulnerability:**
  Breaks `import requests` outright on Python builds without `ssl`, distributions pointing `requests.certs.where()` at a CA directory, minimal environments lacking the default CA file (even when using `REQUESTS_CA_BUNDLE`, `verify=False`, or plain HTTP), and read-only zipped import environments; silently breaks post-import `pyopenssl`/`truststore` TLS injection, CA bundle rotation, and runtime `DEFAULT_CA_BUNDLE_PATH`/`SSLKEYLOGFILE` configuration.

### 5. Removing default CA bundle assignment from `cert_verify()` silently changes trust-store verification for HTTPS-over-HTTPS proxy tunnels and `get_connection()` subclasses

- **Priority:** Medium
- **Location:** `src/requests/adapters.py`, lines 297–318
- **Evidence:**
  In `HTTPAdapter.cert_verify()` (`src/requests/adapters.py:297-318`), when `verify is True`, the PR removes the fallback that set `conn.ca_certs = extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH)` (or `conn.ca_cert_dir`), assuming the connection always carries `_preloaded_ssl_context`. That assumption fails on two supported paths:
  1. **HTTPS requests tunneled through an HTTPS proxy (TLS-in-TLS) with `verify=True`:** When connecting to an `https://` target via an `https://` proxy, `HTTPSConnection.connect()` establishes the outer TLS connection to the proxy via `self._connect_tls_proxy()` (`urllib3/connection.py:832-837`). Because this is a CONNECT tunnel (`self.proxy_is_forwarding` is `False`), `_connect_tls_proxy()` (`urllib3/connection.py:964-971`) sets `ssl_context = None` and inherits `ca_certs = self.ca_certs` and `ca_cert_dir = self.ca_cert_dir`. Because `cert_verify()` left `conn.ca_certs` and `conn.ca_cert_dir` as `None`, `_ssl_wrap_socket_and_match_hostname()` (`urllib3/connection.py:1031-1068`) creates a fresh `SSLContext` and calls `context.load_default_certs()` (the OS trust store) instead of using `DEFAULT_CA_BUNDLE_PATH`.
  2. **`HTTPAdapter` subclasses using the documented `get_connection()` + `cert_verify()` methods:** `HTTPAdapter.get_connection()` (`src/requests/adapters.py:406-433`) does not call `_urllib3_request_context()` and does not attach `_preloaded_ssl_context`. Any subclass overriding `send()` that obtains a pool via `self.get_connection()` and validates it via `self.cert_verify(conn, url, verify=True, cert=cert)` now leaves both `conn.ssl_context` and `conn.ca_certs` as `None`, causing `urllib3` to fall back to OS default certs instead of `DEFAULT_CA_BUNDLE_PATH`.
- **Failure / Vulnerability:**
  Outer TLS verification for HTTPS proxies (TLS-in-TLS) and HTTPS connections in `get_connection()`-based `HTTPAdapter` subclasses silently stop using `DEFAULT_CA_BUNDLE_PATH` (`certifi` or a custom `requests.certs.where()`) and instead verify against the OS trust store, causing unexpected trust-store divergence and TLS verification failures in environments without system root certificates (e.g., minimal containers or zipped `certifi` bundles).
