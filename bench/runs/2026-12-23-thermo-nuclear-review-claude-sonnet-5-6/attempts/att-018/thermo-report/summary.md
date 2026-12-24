# Thermo-nuclear review: psf/requests#6667 (`8dd3b26b..4089f3dc`)

**Verdict: do not ship as is.** The change passes one process-wide `SSLContext` to every default (`verify=True`) HTTPS pool. urllib3 writes per-connection state into the context it is given, so client certificates and CA certificates now carry over between requests, sessions and threads.

**How this was checked.** I ran probes against local TLS servers at both the head and the merge-base, with a test CA standing in for the certifi bundle (urllib3 2.8.1, Python 3.13). "Base" and "head" below are those runs. In the existing TLS-related tests in `test_requests.py` and `test_adapters.py`, 36 passed, 1 was skipped and 3 failed. Two of the failures are the known ones. The third, `test_different_connection_pool_for_mtls_settings`, fails at the merge-base too (expired certificate). None of the findings below is caught by those tests.

## Findings

### 1. [P0] Client certificates are loaded into the shared context and sent on other requests

**Where:** `src/requests/adapters.py:94-95`, with the shared object created at lines 75-78.

**Trace:** For `verify=True`, the pool gets `ssl_context=_preloaded_ssl_context` as well as the caller's `cert_file` and `key_file`. On connect, urllib3's `ssl_wrap_socket` calls `context.load_cert_chain(certfile, keyfile)` on whatever context it was given (`urllib3/util/ssl_.py`). At base, no context was passed, so each connection built its own. Now the certificate and private key stay in the module global until another `cert=` request overwrites them.

**Observed:**
- One `requests.get(A, cert=alice)` was followed by `requests.Session().get(B)` with no `cert`. Server B, on a different port and from a new session, saw the client as **alice**. At base it saw `anonymous`.
- Four threads, each with its own client certificate, made 600 requests in total. At head, 75 were authenticated as the wrong identity or as anonymous (for example, `alice` arrived as `bob`), and 190 raised exceptions. At base there were 0 of each.

**Impact:** Any server that asks for a client certificate, and that the process later contacts with default settings, receives another caller's mTLS identity. In multi-tenant clients, one tenant's requests can be authenticated as another tenant. No unusual configuration is needed beyond using `cert=` with the default `verify`.

**Direction:** Never hand a shared context to a connection that has a client certificate. Any reuse must also account for findings 2 to 4.

### 2. [P1] A private CA configured on one adapter becomes trusted by the whole process

**Where:** `src/requests/adapters.py:94-95` and `304-317`.

**Trace:** `ca_certs`, `ca_cert_dir` or `ca_cert_data` set through `init_poolmanager(**pool_kwargs)` or `proxy_manager_for(**proxy_kwargs)` are merged with the per-request `ssl_context`. urllib3 then calls `context.load_verify_locations(...)` on the global context. `cert_verify` also no longer overwrites `conn.ca_certs` when `verify=True`, so a manager-level `ca_certs` now takes effect.

**Observed:** A plain `requests.get` to a server signed by a private CA failed. One request through an adapter configured with that CA succeeded. The same plain `requests.get` then **succeeded**. This happened with both `ca_cert_data` and `ca_certs`. At base, the plain request kept failing in both cases. With `ca_certs`, base did not even trust the CA on the adapter itself, because `cert_verify` replaced it with certifi.

**Impact:** A CA meant for one internal service (or a test or interception CA) can then vouch for any hostname, for every later `verify=True` request in the process. The trust cannot be removed without restarting.

### 3. [P1] An adapter's own `ssl_context` is silently replaced

**Where:** `src/requests/adapters.py:94-95`.

**Trace:** urllib3's `_merge_pool_kwargs` gives per-request `pool_kwargs` precedence over the manager's `connection_pool_kw`. The new per-request `ssl_context` therefore overrides one supplied through `init_poolmanager(ssl_context=...)`. `proxy_manager_for(ssl_context=...)` goes through the same merge, since `_get_connection` passes the same `pool_kwargs` to proxy managers.

**Observed:** An adapter with a context trusting a private CA returned 200 at base and raised `CERTIFICATE_VERIFY_FAILED` at head.

**Impact:** This breaks a standard `HTTPAdapter` extension point for every default request. It affects private PKI and OS trust-store contexts. Custom ciphers, options and verify flags on the caller's context are discarded the same way, with no error.

### 4. [P1] Adapter TLS version limits are ignored, so a TLS 1.3 minimum can connect over TLS 1.2

**Where:** `src/requests/adapters.py:94-95`.

**Trace:** urllib3's `_ssl_wrap_socket_and_match_hostname` applies `ssl_minimum_version`, `ssl_maximum_version` and `ssl_version` only when it builds the context itself (`ssl_context is None`). A context is now always supplied for `verify=True`.

**Observed:** An adapter with `ssl_minimum_version=TLSVersion.TLSv1_3` was pointed at a server capped at TLS 1.2. Base refused the handshake. Head returned **200**.

**Impact:** A security policy configured by the caller is dropped silently.

### 5. [P1] `import requests` crashes on Python built without `ssl`

**Where:** `src/requests/adapters.py:75`.

**Trace:** `create_urllib3_context()` runs at module import. Without `ssl`, urllib3 raises `TypeError` from it.

**Observed:** With `ssl` blocked in `sys.modules`, the import raised `TypeError: Can't create an SSLContext object without an ssl module` at head and succeeded at base.

**Impact:** Such environments can no longer use requests at all, even for plain HTTP.

### 6. [P2] `cert_verify` with `verify=True` no longer pins the CA bundle on the connection

**Where:** `src/requests/adapters.py:297-317`.

**Trace:** `cert_verify` and `get_connection` are documented as surfaces for subclasses. A pool obtained through `get_connection(url)`, or from the subclass's own `PoolManager`, has no preloaded context. `cert_verify` now sets neither a bundle nor a context on it, and it no longer resets a bundle left there by an earlier call.

**Observed with `get_connection` plus `cert_verify`:**
- `verify=True` against a server trusted by the default bundle succeeded at base. At head it failed with `ca_certs=None`, because urllib3 fell back to the OS store.
- After one `verify="private.pem"` call, a `verify=True` call on the same pool **succeeded** against the private-CA server at head. At head `ca_certs` was still `private.pem`. At base it had been reset to the default bundle.

**Impact:** Subclass-based adapters silently change trust store, and custom CA trust persists into later default requests on the same pool.

### 7. [P2] HTTPS proxies are now verified against the OS store instead of certifi

**Where:** `src/requests/adapters.py:304-317`.

**Trace:** For a CONNECT tunnel through an `https://` proxy with no `proxy_ssl_context`, urllib3's `_connect_tls_proxy` passes `ssl_context=None` and `ca_certs=self.ca_certs` for the proxy leg. Base set that to certifi through `cert_verify`. Head leaves it `None`, so urllib3 builds a context and calls `load_default_certs()`. The preloaded context covers only the leg to the target.

**Observed:** With a proxy certificate issued by the default-bundle CA, base returned 200. Head raised `ProxyError` with `CERTIFICATE_VERIFY_FAILED`.

**Impact:** HTTPS proxies stop working where the OS store lacks the issuer (slim containers, some Python distributions). Elsewhere, proxy trust silently widens to the OS roots.

### 8. [P2] Subclasses that force `verify=False` in `cert_verify` now raise `ValueError`

**Where:** `src/requests/adapters.py:94-95`.

**Trace:** `_get_connection` sees the caller's `verify=True` and attaches the preloaded context, which has `check_hostname=True`. An override then calls `super().cert_verify(..., False, ...)`, which sets `conn.cert_reqs="CERT_NONE"`. urllib3 assigns `context.verify_mode = CERT_NONE` before it touches `check_hostname`.

**Observed:** Head raised `ValueError: Cannot set verify_mode to CERT_NONE when check_hostname is enabled.` Base returned 200.

**Impact:** Adapters that disable verification this way fail on every request, with an exception that is not a `requests` exception. If something had already set `check_hostname=False` on the shared context, this assignment would instead change `verify_mode` on the object other threads use (from code reading; not run).

### 9. [P2] A missing or directory default CA bundle now makes `import requests` fail

**Where:** `src/requests/adapters.py:76-78`.

**Trace:** `load_verify_locations(cafile)` runs unguarded at import. The removed `cert_verify` code checked the path lazily, raised a descriptive `OSError`, and accepted a directory through `ca_cert_dir`. `certs.py` explicitly invites packagers to redefine `where()`.

**Observed:** A nonexistent path gave `FileNotFoundError` at import, and a directory gave `IsADirectoryError`. Base imported fine in both cases.

**Impact:** Frozen or repackaged apps with a broken or relocated bundle, and distributions that point `where()` at a CA directory, cannot import requests. This applies even if they only use HTTP, `verify=False` or `verify="/path"`.

### 10. [P3] Changing the default CA bundle after import no longer has any effect

**Where:** `src/requests/adapters.py:75-78` and `304-317`.

**Trace (code reading):** Base read `DEFAULT_CA_BUNDLE_PATH` from the `requests.adapters` module globals on every verified request. Head reads it once at import.

**Impact:** Applications or shims that reassign `requests.adapters.DEFAULT_CA_BUNDLE_PATH` after import are silently ignored. Their requests keep using the original trust anchors.
