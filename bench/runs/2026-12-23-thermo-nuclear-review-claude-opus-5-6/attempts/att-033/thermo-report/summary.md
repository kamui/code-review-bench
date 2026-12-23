# Thermo-nuclear review: psf/requests#6667

Range: `8dd3b26b..4089f3dc`, one file, `src/requests/adapters.py`.

**Verdict: do not merge as is.** The performance goal is sound, and sharing an `SSLContext` is safe while nobody reconfigures it. But urllib3 does reconfigure the context it is given: it sets `verify_mode` and `check_hostname`, and it calls `load_cert_chain()` and `load_verify_locations()` on it for each connection. This change hands urllib3 one process-wide context for every `verify=True` request, so per-request TLS state now leaks between unrelated sessions. Forcing that context in also discards TLS settings made on custom adapters, and dropping `conn.ca_certs` removes the certifi bundle from paths that never use the shared context.

Findings 1 to 7 were reproduced by running the merge-base and head versions of `adapters.py` side by side against local TLS servers (Python 3.13, urllib3 2.8.1). Each one behaves correctly on the merge-base and fails on the head. In those probes the default CA bundle was replaced by a throwaway test CA.

## Findings

### 1. [High] A client certificate given to one request is presented to other servers by unrelated sessions

File: `src/requests/adapters.py`, lines 94-95 (context defined at lines 75-78)

With `verify=True`, `_urllib3_request_context()` puts the global `_preloaded_ssl_context` in the pool kwargs and also adds `cert_file`/`key_file` when `cert=` is set. On connect, urllib3's `ssl_wrap_socket()` runs `context.load_cert_chain(certfile, keyfile)` on the context it was given, which is now the global one. Nothing ever unloads that certificate. Separate pool keys do not help, because the different pools share the same context object.

Evidence: one session requested server A with `cert=client.pem`. A brand-new session then requested server B with no `cert`, and B asks for an optional client certificate. On the head, B received the `tenant-a.example` client certificate. On the merge-base, B received none.

Impact: after any `requests.get(url, cert=...)`, every later default-verified connection in the process will authenticate with that identity to any server that asks for a client certificate. This discloses the identity to third parties. In a multi-tenant process, a request can also be authenticated as the wrong tenant. Requests that use client certificates need their own context, not the shared one.

### 2. [High] The shared context silently overrides TLS settings configured on custom adapters

File: `src/requests/adapters.py`, lines 94-95

`connection_from_host(pool_kwargs=...)` merges the request's kwargs over the `PoolManager`'s own, so the new `ssl_context` entry replaces any `ssl_context` an adapter passed to `init_poolmanager()`. When a context is supplied, urllib3 also skips `create_urllib3_context()`, the only place `ssl_version`, `ssl_minimum_version` and `ssl_maximum_version` are applied, so those are ignored too. `verify=True` is the default, so this affects ordinary calls. Subclassing `init_poolmanager()` to pass `ssl_version` is the documented recipe in `docs/user/advanced.rst` ("Example: Specific SSL Version").

Evidence: an adapter built like the documented example with `ssl_version=PROTOCOL_TLSv1_2` negotiated TLS 1.2 on the merge-base and TLS 1.3 on the head, and `ssl_maximum_version` behaved the same way. An adapter passing its own `ssl_context`, trusting a private CA, returned 200 on the merge-base and failed with `CERTIFICATE_VERIFY_FAILED` on the head.

Impact: adapters that supply a private CA, a client certificate, a cipher list or a protocol limit through these arguments stop working. Where the connection still succeeds, the configured TLS policy is dropped with no error. The default context should only be used when the adapter has not configured TLS itself.

### 3. [High] Plain `http://` requests through an `https://` proxy now raise `ValueError`

File: `src/requests/adapters.py`, lines 94-95 and 318-319

For an `http://` target, `ProxyManager.connection_from_host()` returns a pool for the proxy itself. With an `https://` proxy that is an HTTPS pool, and it now carries `_preloaded_ssl_context`. `cert_verify()` checks the target URL, sees `http`, and sets `conn.cert_reqs = "CERT_NONE"`. On connect, urllib3 assigns `context.verify_mode = CERT_NONE` to the shared context, whose `check_hostname` is `True`. Python rejects that combination.

Evidence: `get("http://example.test/", proxies={"http": "https://localhost:PORT"})` returned 200 on the merge-base. On the head it raised a bare `ValueError: Cannot set verify_mode to CERT_NONE when check_hostname is enabled.` and the proxy received no request.

Impact: this proxy configuration is completely broken with default arguments, and the error is not a `RequestException`, so callers' normal handling misses it. There is also a security side to it. If `check_hostname` on the shared context has already been turned off, the assignment succeeds and switches the global context to `CERT_NONE`. An adapter that uses `assert_hostname` turns it off, and running one first did leave the shared context at `CERT_NONE` in the probe. urllib3 sets `verify_mode` again before each handshake, but a concurrent HTTPS request can be caught between its own assignment and its handshake, and would then skip certificate verification. That race was traced in the code, not triggered.

### 4. [High] HTTPS requests tunnelled through an `https://` proxy verify the proxy against the system store instead of certifi

File: `src/requests/adapters.py`, lines 298-317

When tunnelling, urllib3's `_connect_tls_proxy()` does not use the pool's `ssl_context` for the TLS connection to the proxy. It builds a new context from the connection's `ca_certs` and `ca_cert_dir`. `cert_verify()` used to set `conn.ca_certs` to the certifi bundle for `verify=True`, and now leaves both unset. urllib3 therefore falls back to `load_default_certs()`. The new comment, which says the connection "will be using a context with the default certificates already loaded", is not true for this connection.

Evidence: with a proxy whose certificate is trusted by the default bundle but not by the system store, the merge-base returned 200 and the head raised `ProxyError ... CERTIFICATE_VERIFY_FAILED`. In the reverse case, with a proxy trusted only by the system store, the merge-base rejected it and the head accepted it.

Impact: HTTPS proxies stop working on hosts with no usable system CA store, such as slim containers. Elsewhere, the trust anchors for the proxy connection change silently from certifi to whatever the operating system trusts.

### 5. [Medium] A private CA set by one adapter becomes trusted by every session in the process

File: `src/requests/adapters.py`, lines 94-95 (context defined at lines 75-78)

If the connection has `ca_certs` or `ca_cert_dir` set, urllib3 calls `load_verify_locations()` on the supplied context, which is now the global one. That happens when a subclass overrides `cert_verify()` to set `conn.ca_certs`, or passes `ca_certs` to `init_poolmanager()`. The added CA is never removed.

Evidence: a plain session was refused by a private-CA server with an `SSLError`. An adapter whose `cert_verify()` override sets `conn.ca_certs` to that CA then connected once. A new plain session, without the adapter, then got 200 from the same server on the head, and was still refused on the merge-base.

Impact: trust meant for one mounted adapter widens to all `verify=True` traffic in the process. The holder of that private CA can then impersonate any host to unrelated sessions. Results also depend on request order.

### 6. [Medium] `cert_verify()` no longer supplies the CA bundle to connections obtained from the public `get_connection()`

File: `src/requests/adapters.py`, lines 298-317

`cert_verify()` now assumes that the pool came from `_get_connection()` and already carries the preloaded context. The public `get_connection()` still exists, still returns a pool with no `ssl_context`, and is documented for use by subclasses, as is `cert_verify()`. An adapter that overrides `send()` and calls the two together, as `HTTPAdapter.send()` itself did before `_get_connection()` was added, gets a connection with neither a context nor `ca_certs`.

Evidence: calling `get_connection(url)`, then `cert_verify(conn, url, True, None)`, then `conn.urlopen()` against a server trusted by the default bundle returned 200 on the merge-base. On the head it failed with `CERTIFICATE_VERIFY_FAILED`, because urllib3 had loaded the system store.

Impact: third-party adapters with their own `send()` switch from certifi to the system trust store without notice, and fail where that store is missing or different.

### 7. [Medium] `import requests` now fails when the CA bundle or the `ssl` module is unavailable

File: `src/requests/adapters.py`, lines 75-78

The context is created and the bundle loaded at import time, with no guard. Previously the bundle was only touched by a verified HTTPS request, and a missing file produced an explanatory `OSError` from `cert_verify()`. `src/requests/__init__.py` deliberately tolerates a missing `ssl` module (`except ImportError: ssl = None`).

Evidence: with `DEFAULT_CA_BUNDLE_PATH` pointing at a missing file, loading the module succeeded on the merge-base and raised `FileNotFoundError: [Errno 2] No such file or directory`, with no path in the message, on the head. With `ssl` made unimportable, `import requests` succeeded on the merge-base and raised `TypeError: Can't create an SSLContext object without an ssl module` on the head.

Impact: frozen or repackaged applications that omit `cacert.pem`, and Python builds without `ssl`, can no longer import the library. That includes programs that only use `http://`, `verify=False`, or their own bundle through `verify="/path"` or `REQUESTS_CA_BUNDLE`. Creating the context on first use would avoid this.

## Checked, not reported as findings

- **Directory passed as `verify`:** using `ca_cert_dir` in `_urllib3_request_context()` is correct. The old code passed a directory as `ca_certs`.
- **Pool separation:** `verify=False`, `verify=True` and custom bundles still get separate pools.
- **Zipped certifi:** `extract_zipped_paths()` is still applied, so loading from a zip file is preserved.
- **Import order:** the context class is now fixed at import. Tools that replace urllib3's `SSLContext` afterwards no longer affect `verify=True` requests; a stand-in replacement class was used on the merge-base and bypassed on the head. Such tools generally ask to be installed first, so this is noted only.
- **Import cost:** loading `adapters.py` took about 17 ms instead of about 6 ms here.

## Tests

The focused TLS, adapter and proxy selection gave 38 passed and 3 failed. None of the three failures is attributed to this change. `test_pyopenssl_redirect` and `test_different_connection_pool_for_tls_settings_verify_bundle_unexpired_cert` are the known fixture failures. `test_different_connection_pool_for_mtls_settings` fails on its `verify=False` request because the server rejects the fixture client certificate as expired; that request does not use the new context. The existing mTLS test therefore gives no coverage on this machine, and the change adds no tests for any of the behaviours above.
