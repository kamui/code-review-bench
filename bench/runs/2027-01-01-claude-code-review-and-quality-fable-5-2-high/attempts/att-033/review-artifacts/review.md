## Review: psf/requests#6667 — Avoid reloading root certificates to improve concurrent performance

**Reviewed ref:** `review-head` at `4089f3dc65f783beaa53cc032958ab625440d0ac`, range `main...review-head` (merge-base `8dd3b26bf59808de24fd654699f592abf6de581e`). Before any run, `git status --short` was empty and `git rev-parse HEAD` matched the PR head; both were re-checked after the last run and the clone is unchanged.

**Verdict: Request changes.** The performance idea is sound, but sharing one mutable `SSLContext` across every `verify=True` pool introduces three regressions that I reproduced at the head: a client certificate leaks into unrelated requests, adapter-supplied contexts are discarded, and plain-HTTP requests through an HTTPS proxy crash. Two further regressions (default bundle lost on non-injected pools, import-time failure) and the absence of tests are required changes.

### Context

- [x] I understand what this change does and why

`load_verify_locations()` is slow, and urllib3 calls it on every new connection when `ca_certs` is set. The PR builds one `SSLContext` at import with the default bundle loaded, passes it as `ssl_context` in the pool kwargs when `verify is True`, and stops setting `conn.ca_certs` in `cert_verify()` for that case. It also routes a directory-valued `verify` to `ca_cert_dir` in the pool kwargs. One file, +28/−18, a single logical change: sizing is fine.

The thread's open question was whether a shared `SSLContext` is safe; the answer given was "yes, unless it is reconfigured after use". The findings below turn on the fact that urllib3 reconfigures whatever context it is handed on every connect (`verify_mode`, `check_hostname`, `load_cert_chain`, `set_alpn_protocols`).

### Findings

Ordered by leverage. Unprefixed items are required before merge. Every item except the last is a regression introduced by this change; the last is pre-existing and labelled as such.

#### 1.

**Critical:** `src/requests/adapters.py:94-95` (with `:102-109`) — a client certificate used on one request is presented on every later `verify=True` request in the process. **Regression introduced by this change.**

`_urllib3_request_context()` now hands the single module-level `_preloaded_ssl_context` to urllib3 together with `cert_file`/`key_file`. urllib3 does not copy a context it is given: on connect, `ssl_wrap_socket()` calls `context.load_cert_chain(certfile, keyfile)` on it (`urllib3/util/ssl_.py:429-433` in the installed 2.8.0). The client certificate therefore becomes part of the process-global context and stays there.

Confirmed at the head with a scratch probe (two local TLS servers that request a client certificate; the module context swapped for an identically built one that trusts the fixture CA):

1. fresh context, `Session().get(url)` with no `cert` → HTTP 200, server saw no client certificate;
2. `Session().get(url, cert=(client.pem, client.key))` → the client certificate is sent (the fixture certificate is expired on this machine, so the server answers `CERTIFICATE_EXPIRED`);
3. a **new** `Session`, a **different** server, **no** `cert` argument → the server again answers `CERTIFICATE_EXPIRED`, i.e. the same client certificate was presented.

At the merge-base step 3 cannot happen: no `ssl_context` is passed, so urllib3 builds a fresh context per connection.

**Why it matters:** A client identity supplied for one host is disclosed to, and can authenticate the process against, any other TLS server that asks for a client certificate, across sessions, adapters and threads. It also breaks requests that used to work: the last certificate loaded wins for the whole process, so two sessions with different client certificates interfere, and a stale or wrong certificate makes unrelated no-`cert` requests fail. The earlier thread concluded a shared `SSLContext` is safe "as long as you don't reconfigure it once it is used"; this is exactly that reconfiguration.

**Suggested fix:** Never give the shared context to a pool that carries per-request TLS state. Minimal form:

```python
elif verify is True:
    if client_cert is None:
        pool_kwargs["ssl_context"] = _preloaded_ssl_context
    else:
        pool_kwargs["ca_certs"] = extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH)
```

If mTLS callers should also get the speed-up, cache one preloaded context per `(cert_file, key_file)` instead of sharing one. Add a regression test: request with `cert=`, then a request without it to an mTLS `TLSServer`, and assert `sock.getpeercert()` is empty on the second.

#### 2.

**Critical:** `src/requests/adapters.py:94-95` — an `ssl_context` that an `HTTPAdapter` subclass passes through `init_poolmanager()` is silently replaced whenever `verify=True`. **Regression introduced by this change.**

`pool_kwargs` are per-request overrides: `PoolManager._merge_pool_kwargs()` lets them win over `connection_pool_kw`. Before this change the override for `verify=True` was only `cert_reqs`, so an adapter-level `ssl_context` survived. Now `ssl_context` is overridden with `_preloaded_ssl_context`.

Confirmed at the head with a scratch probe: for an adapter whose `init_poolmanager()` sets `kwargs["ssl_context"] = custom`, `_get_connection(req, verify=False)` returns a pool whose `conn_kw["ssl_context"] is custom`, while `_get_connection(req, verify=True)` returns a pool whose context is `_preloaded_ssl_context`. The custom context is only honoured when verification is off.

Because urllib3 only reads `ssl_version`, `ssl_minimum_version` and `ssl_maximum_version` when it builds the context itself (`urllib3/connection.py:1030-1040`), those adapter-level pool options are dropped for `verify=True` as well. That includes the example in Requests' own documentation, which passes `ssl_version=` from `init_poolmanager()` (`docs/user/advanced.rst:1017-1033`); this part is by reading, not run.

**Why it matters:** Overriding `init_poolmanager()` is how Requests tells users to customise TLS (the docs show `ssl_version`; passing an `ssl_context` the same way is the usual route to a pinned minimum TLS version, restricted or legacy ciphers, an OS or private trust store, or legacy renegotiation flags). After this change those settings are dropped without any error under the default `verify=True`: hardened configurations are silently downgraded to urllib3 defaults, and private-CA configurations start failing with `CERTIFICATE_VERIFY_FAILED`.

**Suggested fix:** Only inject the default when the pool manager has no context of its own, and apply the same rule to proxy managers. For example pass the manager's kwargs into the helper:

```python
def _urllib3_request_context(request, verify, client_cert, poolmanager):
    ...
    has_own_context = poolmanager.connection_pool_kw.get("ssl_context") is not None
    ...
    elif verify is True and not has_own_context:
        pool_kwargs["ssl_context"] = _preloaded_ssl_context
```

Add a test that mounts an adapter with a custom context and asserts the pool returned for `verify=True` still uses it.

#### 3.

**Critical:** `src/requests/adapters.py:94-95` (interacting with `cert_verify`, `:318-321`) — an `http://` URL sent through an `https://` proxy now fails with a bare `ValueError` under the default `verify=True`. **Regression introduced by this change.**

The shared context is injected for every scheme, not only for `https` request URLs. For an `http://` URL routed through an `https://` (forwarding) proxy the pool is an `HTTPSConnectionPool` to the proxy, so it keeps `ssl_context=_preloaded_ssl_context`. `cert_verify()` then takes its `else` branch, because the request URL does not start with `https`, and sets `conn.cert_reqs = "CERT_NONE"`. On connect urllib3 executes `context.verify_mode = CERT_NONE` on the shared context, which has `check_hostname=True`.

Confirmed at the head with a scratch probe (local TLS server standing in for the proxy, urllib3 2.8.0): `Session().get("http://example.invalid/", proxies={"http": "https://localhost:<port>"})` raises

```
ValueError: Cannot set verify_mode to CERT_NONE when check_hostname is enabled.
```

from `urllib3/connection.py:1042` (`_connect_tls_proxy` → `_ssl_wrap_socket_and_match_hostname`). It is not wrapped in a `requests` exception. At the merge-base no context is passed, urllib3 builds a fresh `CERT_NONE` context, and the request goes through.

Not run, by reading only: when the shared context has `check_hostname=False` (urllib3 1.26.x builds its contexts that way and is inside the supported `urllib3>=1.21.1,<3` range; on 2.x any pool using `assert_hostname` or `assert_fingerprint` flips it permanently), the same assignment succeeds and switches the process-global context to `CERT_NONE` until the next connection resets it, which races with concurrent `verify=True` handshakes.

**Why it matters:** Every plain-HTTP request through an HTTPS proxy breaks with default settings, and the exception type is one no caller catches (`ValueError`, not `RequestException`). In the `check_hostname=False` variant the failure is quieter and worse: a process-wide verification setting is toggled by an unrelated request.

**Suggested fix:** Restrict the shared context to pools whose settings urllib3 will re-apply identically on every connect: `https` request URL, `CERT_REQUIRED`, no client certificate, no adapter-level context.

```python
elif verify is True and scheme == "https" and client_cert is None:
    pool_kwargs["ssl_context"] = _preloaded_ssl_context
```

Add a test for an `http://` URL through a `TLSServer` acting as the proxy.

#### 4.

`src/requests/adapters.py:297-317` — `cert_verify(verify=True)` no longer attaches the default CA bundle, so every TLS leg that does not use the injected context falls back to the operating-system trust store instead of certifi. **Regression introduced by this change.**

The removed lines set `conn.ca_certs = extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH)` on the pool. The replacement relies on the pool having been given `_preloaded_ssl_context`. Two paths do not get that context, and urllib3 then calls `context.load_default_certs()` because `ca_certs`, `ca_cert_dir` and `ca_cert_data` are all empty (`urllib3/connection.py:1062-1068`):

- **HTTPS URL tunnelled through an `https://` proxy.** For a tunnelling proxy urllib3 deliberately does not use the pool's `ssl_context` for the proxy leg (`connection.py:964`: `ssl_context = self.ssl_context if self.proxy_is_forwarding else None`) and inherits `self.ca_certs` instead. Probe at the head: after `_get_connection(req, True, proxies={"https": "https://proxy.invalid:3128"})` plus `cert_verify(pool, url, True, None)`, `pool.ca_certs is None`, `pool.ca_cert_dir is None` and `pool.proxy_config.ssl_context is None`. At the merge-base `pool.ca_certs` is the certifi bundle. Checked by reading plus pool state; no end-to-end run, since there is no HTTPS-proxy fixture.
- **Pools not built by `_urllib3_request_context()`.** `get_connection()` and `cert_verify()` are documented subclass hooks. Probe at the head: `a.get_connection("https://example.invalid/")` followed by `a.cert_verify(pool, url, True, None)` leaves `pool.ca_certs is None` with no `ssl_context`. Adapters that override `_get_connection`/`send` and build the pool themselves are in the same position.

**Why it matters:** Requests' documented default is the certifi bundle, including the zip-extracted bundle in frozen apps that the first review round called "critical behavior". On hosts without a usable system store (slim containers, frozen apps) these connections now fail verification; elsewhere the set of trusted roots silently changes to whatever the OS ships. Neither is announced or tested.

**Suggested fix:** Keep the default-bundle assignment for pools that were not given the preloaded context, and do not use the shared context when a proxy is selected (or give the proxy manager a bundle-loaded `proxy_ssl_context`):

```python
if verify is True:
    if conn.conn_kw.get("ssl_context") is None:
        conn.ca_certs = extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH)
else:
    ...  # existing custom-path handling
```

Cover both paths with tests that assert which bundle the pool ends up with.

#### 5.

`src/requests/adapters.py:75-78` — building and loading the context at module import makes `import requests` fail in environments where it used to import. **Regression introduced by this change.**

Confirmed at the head with a scratch probe that imports `requests` in a subprocess:

- certifi pointing at a bundle path that does not exist → `FileNotFoundError: [Errno 2] No such file or directory` raised from `adapters.py:76` during `import requests`;
- interpreter without the `ssl` module → `TypeError: Can't create an SSLContext object without an ssl module` raised from `adapters.py:75` during `import requests`. The traceback reaches `adapters.py` through `requests/__init__.py`, whose existing `try: import ssl / except ImportError` guard shows that an ssl-less interpreter is a case the package handles.

At the merge-base neither statement exists: a missing bundle surfaced only on a `verify=True` HTTPS request, as `OSError("Could not find a suitable TLS CA certificate bundle, invalid path: ...")`, and nothing in `adapters.py` touched `ssl` at import.

Two quieter consequences of the same lines: the bundle path is frozen at import (patching `DEFAULT_CA_BUNDLE_PATH` or certifi afterwards, or replacing the bundle on disk, no longer affects `verify=True`), and `extract_zipped_paths()` now writes the bundle to the temp directory at import time in zipped apps, even if no HTTPS request is ever made.

**Why it matters:** Programs that only talk plain HTTP, or always pass `verify=False` or their own bundle, now crash at import with an exception that does not mention certificates, and the targeted `OSError` message for a missing default bundle is gone (that branch was deleted from `cert_verify`).

**Suggested fix:** Create the context lazily on first `verify=True` HTTPS use, behind a lock or `functools.lru_cache`, and turn a load failure into the previous `OSError` message:

```python
@functools.lru_cache(maxsize=None)
def _default_ssl_context():
    ctx = create_urllib3_context()
    ctx.load_verify_locations(extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH))
    return ctx
```

If module-level creation is kept, wrap it in `try/except (ImportError, TypeError, OSError)` and fall back to the per-connection `ca_certs` path when it is `None`.

#### 6.

`src/requests/adapters.py:94-100` — the change ships without tests, and the existing suite cannot detect any of the regressions above.

The diff touches one source file and no test file. The selection I ran (`tests/test_requests.py tests/test_adapters.py -k "verify or ssl or cert or tls or adapter or proxy or pool"`) gives 38 passed, 3 failed at the head, and none of the passing tests asserts which context or bundle a `verify=True` pool uses. Specifically missing:

- `verify=True` selects a context that trusts the default bundle and nothing else (the author's own open question in the thread);
- a client certificate does not outlive the request or session it was given to;
- an adapter-supplied `ssl_context` is preserved;
- `verify=<directory>` produces `ca_cert_dir` and a pool key distinct from `verify=<file>` (new branch at `:97-100`, never exercised);
- `http://` through an `https://` proxy, and `https://` through an `https://` proxy.

The skill's condition-inversion experiment (for example swapping the `os.path.isdir` branches at `:97-100`) was **not performed**: the clone is read-only and the run does not permit testing a modified copy, so "would a test catch it" is answered by reading only. No test references `ca_cert_dir`, `_urllib3_request_context`, `cert_verify` or `ssl_context` on the client side.

**Why it matters:** This is security-sensitive default-path code, and the three Critical items are all observable with the fixtures already in `tests/testserver` (`TLSServer` with `mutual_tls=True`).

**Suggested fix:** Add the five cases above to `tests/test_requests.py` alongside the existing `test_different_connection_pool_for_*` tests. Pool-level assertions (`pool.conn_kw["ssl_context"]`, `pool.ca_certs`, `len(poolmanager.pools)`) need no network.

#### 7.

**Consider:** `src/requests/adapters.py:304-317` and `:96-100` — the `verify` → trust-source mapping now lives in two places that must agree.

`_urllib3_request_context()` decides `ssl_context` / `ca_certs` / `ca_cert_dir` for the pool key, and `cert_verify()` repeats the file-versus-directory dispatch on the pool object afterwards. The PR description already notes the second copy may be redundant. The Required item on `cert_verify` above is a direct result of the two copies drifting: one was updated for `verify=True`, the other had its fallback deleted.

The comment at `:305` (`` `verify` must be a str with a path then ``) is also not accurate: any truthy non-`True` value reaches that branch (for example a `pathlib.Path`, which `_urllib3_request_context` ignores because it only tests `isinstance(verify, str)`).

**Why it matters:** Each additional TLS setting has to be added twice, and a mismatch shows up as a pool keyed on one trust source but connected with another.

**Suggested fix:** Extract one helper that resolves `verify` to a single trust-source description (default bundle, file, directory, or none) and have both `_urllib3_request_context()` and `cert_verify()` call it, keeping `cert_verify()` as the compatibility shim for subclass-built pools.

#### 8.

**FYI (pre-existing, not introduced by this change):** `src/requests/adapters.py:318-321` — for an `http://` URL sent through an `https://` proxy, the proxy's TLS certificate is not verified.

`cert_verify()` keys on the request URL (`url.lower().startswith("https")`), not on the scheme of the connection actually being made, so for this case it sets `cert_reqs = "CERT_NONE"` on the `HTTPSConnectionPool` that connects to the proxy. Those lines are unchanged context in this diff and behave the same at the merge-base; they are listed here because they are what collides with the shared context in the third Critical item.

**Why it matters:** A forwarding HTTPS proxy is reached without certificate verification even with `verify=True`, so credentials in `Proxy-Authorization` and the proxied plaintext can be intercepted. Worth its own issue; it should not block this PR.

### Axis summary

**Correctness**
- [ ] Change matches spec/task requirements — the stated goal (no repeated bundle load for `verify=True`) is met on the direct-connection path, but behaviour outside that path changes (findings 1–5)
- [ ] Edge cases handled — client certificates, adapter-level contexts, HTTPS proxies, subclass-built pools
- [ ] Error paths handled — the missing-bundle `OSError` is replaced by an import-time `FileNotFoundError`
- [ ] Tests cover the change adequately — no tests added

**Readability**
- [x] Names are clear and consistent (`_preloaded_ssl_context`, private by convention as the maintainer asked)
- [x] Logic is straightforward
- [ ] No unnecessary complexity — the `verify` dispatch is now duplicated in two functions (Consider item)

**Architecture**
- [ ] Follows existing patterns — introduces process-global mutable TLS state into a module whose state was per-adapter
- [x] No new dependencies (`create_urllib3_context` comes from urllib3, already required)
- [ ] Appropriate abstraction level — the shared context needs an owner that decides when it is safe to hand out
- [x] File stays within a healthy size (`adapters.py` is 616 lines)

**Security**
- [x] No secrets in code
- [ ] Credential isolation — client certificate persists across requests, sessions and hosts (Critical 1)
- [ ] TLS policy preserved — adapter-supplied contexts dropped (Critical 2); default trust source changes on proxy and legacy paths (finding 4)
- [x] No injection surface added

**Performance**
- [x] No N+1 patterns, unbounded operations or new hot-path allocations
- The claimed speed-up was **not reproduced**: it needs a live host and the network is unavailable. Locally, building a context and loading the certifi bundle took about 3 ms per call (five samples, 2.7–3.0 ms, OpenSSL 3.5.8), so the import-time cost on this machine is small; the PR description's profile implies roughly 23 ms per call on OpenSSL 3.0.2.
- Scope note: the optimisation applies only when `verify is True`. With `REQUESTS_CA_BUNDLE` or `CURL_CA_BUNDLE` set, or `verify` given as a path, `verify` is a string and the bundle is still loaded on every new connection.

### Verification

- [ ] Tests pass — see below
- [x] Build succeeds (package imports and the selected tests collect at the head)
- [ ] Manual verification done — the author reports checking `https://invalid.badssl.com`; not repeatable here (no network)

What I ran, all at the head, offline, with the provisioned virtualenv (Python 3.13.15, urllib3 2.8.0, OpenSSL 3.5.8):

- `tests/test_requests.py tests/test_adapters.py -k "verify or ssl or cert or tls or adapter or proxy or pool"` → **38 passed, 3 failed**.
  - `test_pyopenssl_redirect` and `test_different_connection_pool_for_tls_settings_verify_bundle_unexpired_cert` are the two failures documented for this machine at the merge-base as well (fixture certificates lack an Authority Key Identifier under the installed OpenSSL).
  - `test_different_connection_pool_for_mtls_settings` also fails, with `SSLV3_ALERT_CERTIFICATE_EXPIRED` from the test server. The only call in that test not wrapped in `pytest.raises` is `s.get(url, verify=False, cert=cert)`, a path that receives no context from this change, and my own probe shows the server rejecting the fixture client certificate as expired on this machine's date. I therefore do not attribute it to the change, but I could not run the merge-base to confirm.
- Scratch probes kept outside the clone (`clone-work/probes/`), run through pytest against the head sources: 8 probes, all passing, producing the observations quoted in findings 1–5. To make a local server verifiable, the client-certificate and proxy probes replace `requests.adapters._preloaded_ssl_context` with a context built the same way but trusting the fixture CA; the code path under review is otherwise untouched. A first draft of the client-certificate probe failed because it expected the fixture client certificate to be accepted; it is expired on this machine, so the probe was rewritten to use the server's `CERTIFICATE_EXPIRED` alert as the marker that a certificate was sent.

Limitations:

- The merge-base was not executed (read-only clone, no second checkout permitted). "At the merge-base" statements come from reading `git show main:src/requests/adapters.py` and the installed urllib3 source.
- The condition-inversion (mutation) experiment was not performed, because the run does not permit testing a modified copy.
- No end-to-end HTTPS-proxy tunnel run and no urllib3 1.26 run; the corresponding statements are marked as read-only reasoning in the findings.

### Dead code

None identified. `DEFAULT_CA_BUNDLE_PATH`, `extract_zipped_paths` and `os.path` are all still referenced after the change.

### Change description

The PR body is thorough (reproduction, profile, mechanism). It does not mention the client-certificate, adapter-context or proxy interactions, and commit 1's message describes behaviour that commit 2 reverses; squashing on merge would leave a cleaner history.

### Verdict

- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

**Merge recommendation: do not merge as is.** The smallest acceptable shape is to keep the shared context but hand it out only where urllib3's per-connect reconfiguration is a no-op — `https` request URL, `verify is True`, no client certificate, no adapter-level `ssl_context`, no proxy — fall back to the previous `ca_certs` path everywhere else, create the context lazily, and add the tests listed in finding 6. That keeps the speed-up for the common case the PR targets and removes all five regressions.
