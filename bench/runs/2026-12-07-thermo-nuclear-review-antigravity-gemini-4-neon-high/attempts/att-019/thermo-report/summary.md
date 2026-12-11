# Thermo Nuclear Review — `psf/requests#6667`

Branch range reviewed: `8dd3b26bf59808de24fd654699f592abf6de581e..4089f3dc65f783beaa53cc032958ab625440d0ac` (`src/requests/adapters.py`, +28 / −18).

## Actionable Findings

### 1. [High] Shared `_preloaded_ssl_context` is mutated in-place by mTLS client certificates (`cert=...`), causing cross-request client certificate leakage and concurrency races

- **Priority:** High
- **File & lines:** `src/requests/adapters.py`, lines 75–78 and 94–109
- **Evidence:**
  1. `src/requests/adapters.py:75-78` creates a single module-level `_preloaded_ssl_context = create_urllib3_context()` and loads `DEFAULT_CA_BUNDLE_PATH` into it.
  2. In `_urllib3_request_context()` (`src/requests/adapters.py:94-109`), whenever `verify is True` (the default), `pool_kwargs["ssl_context"] = _preloaded_ssl_context` is set unconditionally — even when `client_cert is not None` (`pool_kwargs["cert_file"]` and optional `pool_kwargs["key_file"]` are set alongside it).
  3. `HTTPAdapter._get_connection()` passes `pool_kwargs` to `HTTPSConnectionPool`, which forwards `ssl_context=_preloaded_ssl_context`, `cert_file`, and `key_file` to `HTTPSConnection` (`urllib3/connectionpool.py:1099-1115`).
  4. During connection setup (`HTTPSConnection.connect()` -> `_ssl_wrap_socket_and_match_hostname()` at `urllib3/connection.py:1040, 1080-1091` -> `ssl_wrap_socket()` at `urllib3/util/ssl_.py:407, 429-433`), `urllib3` reuses the passed `ssl_context` directly and invokes `context.load_cert_chain(certfile, keyfile)` on `_preloaded_ssl_context` in place before performing the TLS handshake (`urllib3/util/ssl_.py:437`).
  5. OpenSSL's `SSL_CTX` retains the loaded client certificate chain and private key permanently (neither `urllib3` nor Python's `ssl.SSLContext` clears them afterwards). This mutation persists even if the mTLS request's TLS handshake fails with `SSLError` (for example, `tests/test_requests.py:2963` triggers `load_cert_chain()` on `_preloaded_ssl_context` before raising `SSLError`).
- **Failure / Vulnerability:**
  - **Cross-request mTLS credential leakage and authentication confusion:** Once any request in the process uses `verify=True` with `cert=...`, every subsequent request in the process using `verify=True` and `cert=None` — across any host, any `Session`, and any thread — shares the mutated `_preloaded_ssl_context`. Any server that requests a client certificate (during handshake via `CertificateRequest` / `CERT_OPTIONAL`, or post-handshake via TLS 1.3 Post-Handshake Authentication, which `create_urllib3_context()` enables via `context.post_handshake_auth = True` at `urllib3/util/ssl_.py:305`) will receive the prior caller's client certificate and a valid private-key signature. This leaks client identity to unrelated or untrusted servers and defeats the mTLS connection-pool isolation between `cert=...` and `cert=None` requests on the same host (allowing unauthenticated or different-tenant requests to silently authenticate as the original mTLS client).
  - **Concurrent mTLS corruption and wrong-identity authentication:** When multiple threads make `verify=True` requests with different `cert=` credentials, they concurrently call `load_cert_chain()` and `wrap_socket()` on the same `_preloaded_ssl_context`. One thread's handshake can present another thread's client certificate, or non-atomic certificate/key updates on the shared `SSL_CTX` can fail with `ssl.SSLError` (`KEY_VALUES_MISMATCH`) and violate OpenSSL's requirement not to reconfigure an `SSL_CTX` while shared across threads.

### 2. [High] Unconditionally setting `pool_kwargs["ssl_context"]` silently overwrites custom `HTTPAdapter` TLS settings and allows adapter kwargs to poison `_preloaded_ssl_context`

- **Priority:** High
- **File & lines:** `src/requests/adapters.py`, lines 94–95
- **Evidence:**
  1. `HTTPAdapter.init_poolmanager()` (`src/requests/adapters.py:221-245`) and `HTTPAdapter.proxy_manager_for()` (`src/requests/adapters.py:247-283`) are documented extension points for subclasses to configure `urllib3` TLS pool kwargs (such as `ssl_context`, `ssl_version`, `ssl_minimum_version`, `ssl_maximum_version`, `ca_cert_data`, `assert_hostname`, and `assert_fingerprint`). Requests' own documentation (`docs/user/advanced.rst:1027-1033`) illustrates this with `Ssl3HttpAdapter` passing `ssl_version=...` to `PoolManager(...)`.
  2. When `verify is True` (the default), `_urllib3_request_context()` (`src/requests/adapters.py:94-95`) now unconditionally sets `pool_kwargs["ssl_context"] = _preloaded_ssl_context`.
  3. `_get_connection()` passes `pool_kwargs` to `self.poolmanager.connection_from_host(..., pool_kwargs=pool_kwargs)` (and `proxy_manager.connection_from_host(...)`). `PoolManager._merge_pool_kwargs()` (`urllib3/poolmanager.py:400-410`) starts from `self.connection_pool_kw` and overwrites every key present in `pool_kwargs`, replacing any custom `ssl_context` configured on the manager with `_preloaded_ssl_context`.
  4. For adapters that configure `ssl_version`, `ssl_minimum_version`, or `ssl_maximum_version` without setting `ssl_context`, `_ssl_wrap_socket_and_match_hostname()` (`urllib3/connection.py:1031-1041`) only constructs a context using those version parameters when `ssl_context is None`. Because `ssl_context` is now `_preloaded_ssl_context`, those parameters are silently ignored.
  5. Conversely, if a custom adapter configures `ca_cert_data` (or `ca_certs`/`ca_cert_dir`) or `assert_hostname`/`assert_fingerprint` in `init_poolmanager()`, those kwargs remain in the merged `request_context` alongside `ssl_context=_preloaded_ssl_context`. `urllib3` then mutates `_preloaded_ssl_context` globally: `ssl_wrap_socket()` (`urllib3/util/ssl_.py:413-415`) calls `_preloaded_ssl_context.load_verify_locations(...)`, permanently adding that adapter's CA certificates to the process-wide trust store, and `_ssl_wrap_socket_and_match_hostname()` (`urllib3/connection.py:1045-1056`) permanently sets `_preloaded_ssl_context.check_hostname = False`.
- **Failure / Vulnerability:**
  - **Broken custom adapters and silent TLS security policy downgrade:** Any `HTTPAdapter` subclass that configures a custom `ssl_context` (e.g., pinned internal CA store, restricted cipher suite, TLS 1.3 minimum, strict `verify_flags` / CRL checks, custom client certs, or an OS trust store) or sets `ssl_version`/`ssl_minimum_version`/`ssl_maximum_version` via `init_poolmanager()` or `proxy_manager_for()` has its TLS configuration silently discarded when `verify=True`, downgrading connections to `_preloaded_ssl_context`'s defaults (TLS 1.2+, default ciphers, and all public CAs in `DEFAULT_CA_BUNDLE_PATH`).
  - **Global trust store poisoning:** Adapter-scoped `ca_cert_data` (or `ca_certs`/`ca_cert_dir`) leaks into the module-global `_preloaded_ssl_context`, causing unrelated requests across the entire process to trust that private CA.

### 3. [High] Plain `http://` requests through an `https://` proxy with default `verify=True` crash with an unhandled `ValueError`

- **Priority:** High
- **File & lines:** `src/requests/adapters.py`, lines 91–101 and 297–321
- **Evidence:**
  1. For a request such as `requests.get("http://example.com", proxies={"http": "https://proxy:8443"})` (default `verify=True`), `_urllib3_request_context()` (`src/requests/adapters.py:88-101`) sets `pool_kwargs["ssl_context"] = _preloaded_ssl_context` and `pool_kwargs["cert_reqs"] = "CERT_REQUIRED"` regardless of `scheme == "http"`.
  2. `_get_connection()` calls `proxy_manager.connection_from_host(scheme="http", host="example.com", port=None, pool_kwargs=pool_kwargs)`. Because `scheme != "https"`, `ProxyManager.connection_from_host()` (`urllib3/poolmanager.py:628-642`) delegates to `super().connection_from_host(self.proxy.host, self.proxy.port, self.proxy.scheme, pool_kwargs=pool_kwargs)`, where `self.proxy.scheme == "https"`. Because the pool scheme is `"https"`, `PoolManager._new_pool()` (`urllib3/poolmanager.py:277-279`) does not strip `SSL_KEYWORDS` and creates an `HTTPSConnectionPool` with `ssl_context=_preloaded_ssl_context`.
  3. `HTTPAdapter.send()` (`src/requests/adapters.py:536`) then calls `self.cert_verify(conn, "http://example.com", verify=True, cert=None)`. Because `url.lower().startswith("https")` is `False` (`src/requests/adapters.py:297`), `cert_verify()` executes the `else` branch (`src/requests/adapters.py:318-321`) and sets `conn.cert_reqs = "CERT_NONE"`.
  4. Because `http://` destinations are forwarded rather than CONNECT-tunneled (`urllib3/util/proxy.py:31-32`), `conn.proxy_is_forwarding` is `True` (`urllib3/connection.py:429-433`). On `HTTPSConnection.connect()` (`urllib3/connection.py:874-876`), `_connect_tls_proxy()` (`urllib3/connection.py:964-965`) passes `ssl_context=self.ssl_context` (`_preloaded_ssl_context`, which was created with `check_hostname=True` at `urllib3/util/ssl_.py:312-314`) and `cert_reqs="CERT_NONE"` to `_ssl_wrap_socket_and_match_hostname()`.
  5. `_ssl_wrap_socket_and_match_hostname()` (`urllib3/connection.py:1040-1042`) executes `context.verify_mode = resolve_cert_reqs("CERT_NONE")` (`ssl.CERT_NONE`) directly on `_preloaded_ssl_context` while `check_hostname` is `True`.
- **Failure / Vulnerability:**
  - CPython's `ssl.SSLContext.verify_mode` setter immediately raises `ValueError: Cannot set verify_mode to CERT_NONE when check_hostname is enabled`. Neither `urllib3` nor `HTTPAdapter.send()` catches `ValueError`, so every plain `http://` request routed through an `https://` proxy with default `verify=True` crashes with an unhandled exception (before this PR, `ssl_context` was `None`, so `urllib3` created a fresh context via `create_urllib3_context(cert_reqs=ssl.CERT_NONE)` which clears `check_hostname` before setting `verify_mode`).
  - Furthermore, if `_preloaded_ssl_context.check_hostname` has already been cleared to `False` elsewhere (e.g., via an adapter setting `assert_hostname`/`assert_fingerprint`), line 1042 instead succeeds in mutating the process-wide `_preloaded_ssl_context.verify_mode` to `ssl.CERT_NONE`.

### 4. [Medium] HTTPS requests tunneled through an HTTPS proxy (`verify=True`) silently stop verifying the proxy against `DEFAULT_CA_BUNDLE_PATH`

- **Priority:** Medium
- **File & lines:** `src/requests/adapters.py`, lines 297–318
- **Evidence:**
  1. When `verify is True`, `HTTPAdapter.cert_verify()` (`src/requests/adapters.py:297-318`) no longer sets `conn.ca_certs = extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH)`, relying instead on `_preloaded_ssl_context` being passed in `pool_kwargs["ssl_context"]`.
  2. For an `https://` request tunneled through an `https://` proxy (`CONNECT`), `HTTPSConnection.connect()` (`urllib3/connection.py:832-837`) calls `self._connect_tls_proxy(self.host, sock)` with `self.proxy_is_forwarding == False`.
  3. In `_connect_tls_proxy()` (`urllib3/connection.py:962-972`), when `proxy_ssl_context` is `None` and the proxy is tunneling (`not self.proxy_is_forwarding`), `urllib3` explicitly sets `ssl_context = None` (`ssl_context = self.ssl_context if self.proxy_is_forwarding else None`) and relies on `ca_certs = self.ca_certs` and `ca_cert_dir = self.ca_cert_dir`.
  4. Because `conn.ca_certs` is now `None`, `_ssl_wrap_socket_and_match_hostname()` (`urllib3/connection.py:1061-1068`) falls back to `context.load_default_certs()` (the OS/OpenSSL default trust store) rather than `DEFAULT_CA_BUNDLE_PATH`.
- **Failure / Vulnerability:**
  - TLS verification of HTTPS CONNECT proxies silently diverges from `DEFAULT_CA_BUNDLE_PATH` (`certifi` or a customized `requests.certs.where()` bundle). In environments where the OS/OpenSSL default store is empty or lacks the proxy's root CA (such as minimal containers without `ca-certificates`, macOS Python.org builds without system certificates, or managed environments using a custom `requests.certs.where()`), HTTPS proxy connections now fail with `ProxyError`/`SSLError` or verify against an unintended trust store.

### 5. [Medium] Eager module-level `_preloaded_ssl_context` initialization crashes `import requests` on directory/missing/unwritable CA bundles or no-`ssl` builds and freezes runtime TLS configuration

- **Priority:** Medium
- **File & lines:** `src/requests/adapters.py`, lines 75–78
- **Evidence:**
  1. `src/requests/adapters.py` is imported unconditionally on `import requests` (`__init__.py:160` -> `api.py` -> `sessions.py:15` -> `adapters.py`), so lines 75–78 execute `create_urllib3_context()` and `_preloaded_ssl_context.load_verify_locations(extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH))` at import time.
  2. `src/requests/certs.py:10-12` documents that Linux distributions and managed environments may override `requests.certs.where()` to return a separately packaged CA bundle. Previously, `cert_verify()` checked `os.path.isdir(cert_loc)` and routed directories to `conn.ca_cert_dir` (`capath`). Now `load_verify_locations(extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH))` passes the path positionally as `cafile`, which fails immediately at import time (`IsADirectoryError` / `PermissionError` / `ssl.SSLError`) when `DEFAULT_CA_BUNDLE_PATH` is a directory.
  3. Previously, `extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH)` and path existence checks ran lazily in `cert_verify()` only when an HTTPS request with `verify=True` was made. Now `import requests` itself raises `FileNotFoundError`/`OSError`/`PermissionError` if `DEFAULT_CA_BUNDLE_PATH` is missing/unreadable or resides inside a zip archive while `tempfile.gettempdir()` is read-only (`src/requests/utils.py:296-302`), even for callers that only use `http://`, pass `verify=False`, set `REQUESTS_CA_BUNDLE`/`CURL_CA_BUNDLE`, or pass an explicit `verify="/path"`. Likewise, Python builds without the `ssl` module — explicitly tolerated by `src/requests/__init__.py:120-136` — now fail at `import requests` with `TypeError: Can't create an SSLContext object without an ssl module` (`urllib3/util/ssl_.py:223-224`).
  4. Constructing and loading `_preloaded_ssl_context` once at import time causes runtime TLS settings to be silently ignored for `verify=True` requests: `os.environ["SSLKEYLOGFILE"]` set after `import requests` (`urllib3/util/ssl_.py:321-326`), post-import `urllib3.contrib.pyopenssl.inject_into_urllib3()` (`urllib3/contrib/pyopenssl.py:141-150`) or other `SSLContext` injectors, runtime patches to `requests.adapters.DEFAULT_CA_BUNDLE_PATH`, and on-disk CA bundle rotations/revocations in long-running processes.
- **Failure / Vulnerability:**
  - Breaks `import requests` completely in previously supported packaging/deployment environments (directory CA bundles, missing default bundle when overridden via env/kwargs or HTTP-only use, zipped bundles on read-only temp filesystems, and no-`ssl` builds).
  - Causes devex and operational regressions: breaks post-import `SSLKEYLOGFILE` TLS debugging, bypasses post-import TLS backend injectors, and prevents long-running services from picking up rotated or revoked CAs on disk.

### 6. [Low] `HTTPAdapter.cert_verify()` no longer loads `DEFAULT_CA_BUNDLE_PATH` when `verify=True`, breaking subclasses that combine `get_connection()` and `cert_verify()`

- **Priority:** Low
- **File & lines:** `src/requests/adapters.py`, lines 297–318
- **Evidence:**
  1. Both `HTTPAdapter.get_connection()` (`src/requests/adapters.py:406-433`) and `HTTPAdapter.cert_verify()` (`src/requests/adapters.py:285-338`) are documented public hooks for subclassing `HTTPAdapter`.
  2. `get_connection()` does not call `_urllib3_request_context()` and therefore returns a connection pool without `_preloaded_ssl_context`.
  3. Because `cert_verify()` (`src/requests/adapters.py:300-317`) now assumes `_get_connection()` attached `_preloaded_ssl_context` and skips setting `conn.ca_certs`/`conn.ca_cert_dir` when `verify is True`, any subclass overriding `send()` or `_get_connection()` that calls `get_connection()` followed by `cert_verify(conn, url, verify=True, cert=cert)` leaves both `ssl_context` and `ca_certs` as `None`.
- **Failure / Vulnerability:**
  - Silently stops loading `DEFAULT_CA_BUNDLE_PATH` for `HTTPAdapter` subclasses using the documented `get_connection()` + `cert_verify()` hooks, causing them to fall back to OS default certificates (`load_default_certs()`) or fail certificate verification where OS root CAs are absent.
