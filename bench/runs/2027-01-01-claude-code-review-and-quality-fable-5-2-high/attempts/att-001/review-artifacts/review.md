## Review: Avoid reloading root certificates to improve concurrent performance (`psf/requests#6667`)

**Verdict: Request changes.** The optimisation works for the plain `verify=True` case, but it hands one process-wide `SSLContext` to urllib3, and urllib3 reconfigures whatever context it is given on every connection. That leaks client certificates between sessions, silently discards adapter-level TLS settings, and breaks plain-HTTP requests through HTTPS proxies. Three findings are Critical and all are regressions against `main`.

**Reviewed ref:** `review-head` at `4089f3dc65f783beaa53cc032958ab625440d0ac`, range `main...review-head` (merge-base `8dd3b26b`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after every run.

### Context

- **Intent:** with `verify=True`, stop urllib3 calling the slow `load_verify_locations()` on every new connection by passing a preloaded module-level context as `ssl_context` and no longer setting `ca_certs`/`ca_cert_dir` on the pool.
- **Shape:** one file, `src/requests/adapters.py`, +28/−18, no tests. Size is fine.
- **Open maintainer question:** the thread settled on "a shared `SSLContext` is safe as long as it is not reconfigured once in use; changing verification settings or mTLS certs can lead to surprising behaviour". Findings 1, 3 and 4 are exactly those reconfigurations, done by urllib3 on requests' behalf.
- **What the change gets right:**
  - The goal is met on the default path: with `verify=True` and nothing else configured, urllib3 no longer loads any CA file per connection.
  - `verify=<directory>` now maps to `ca_cert_dir` in the pool kwargs. At `main` the directory was passed as `ca_certs` and also set as `ca_cert_dir` (by reading).

### Findings

Ordered by leverage. Unless marked otherwise, each was reproduced at the head with a scratch probe kept outside the clone. Behaviour at `main` is from reading the code, because the base could not be executed (see Verification). urllib3 references are to the installed 2.8.0 unless marked 1.26.5.

#### 1. `src/requests/adapters.py:94-95` (with `102-109`) — regression, security

**Critical:** A client certificate passed with `verify=True` is loaded into the process-wide context and is then presented by unrelated sessions.

When `cert=` is set, the pool gets both `ssl_context=_preloaded_ssl_context` and `cert_file`/`key_file`. urllib3 calls `context.load_cert_chain(certfile, keyfile)` on the context it was given (`urllib3/util/ssl_.py:429-433`), so the cert and key stay on the shared context for the life of the process.

Probe: three fresh sessions against a local TLS server that requests an optional client certificate — no cert, `cert=client.pem`, no cert. The server saw a client certificate on `[False, True, True]`; the third session, which never configured one, authenticated as `client@example.test`.

*Why it matters:* any later `verify=True` request from any session or library in the process identifies itself with that certificate to every server that asks for one. Two sessions with different client certs are last-writer-wins, and threads race between `load_cert_chain` and `wrap_socket`. At `main` the cert went into a fresh per-connection context.

*Suggested fix:* never give the shared context to a pool that carries a client cert; fall back to `ca_certs` as `main` did. Add a test that a cert-less session after an mTLS session presents no certificate.

#### 2. `src/requests/adapters.py:94-95` — regression

**Critical:** An adapter's own `ssl_context`, `ssl_version`, `ssl_minimum_version` and `ssl_maximum_version` are silently dropped whenever `verify=True`.

Per-request `pool_kwargs` override the PoolManager's own kwargs (`urllib3/poolmanager.py:400-409`), so a context supplied through `init_poolmanager(..., ssl_context=ctx)` is replaced on the default path. urllib3 reads the `ssl_*version` kwargs only when it builds its own context (`urllib3/connection.py:1031-1040`), so those become no-ops too. That includes the adapter documented in `docs/user/advanced.rst:1017-1033`.

Probe:
- An adapter supplying a context that trusts a private CA got `pool.conn_kw["ssl_context"] is _preloaded_ssl_context`, and the request failed with `CERTIFICATE_VERIFY_FAILED`.
- An adapter passing `ssl_minimum_version=TLSv1_3` ran with a context whose minimum is TLS 1.2.

*Why it matters:* this is the standard extension point for private trust stores, system trust stores, pinned TLS versions, ciphers and password-protected client keys. Those adapters either start failing or, worse, silently lose their hardening. With a string `verify` the adapter's settings are still honoured (by reading), so the behaviour is inconsistent as well.

*Suggested fix:* inject the default context only when the target pool/proxy manager has no TLS configuration of its own in `connection_pool_kw`; otherwise pass `ca_certs` as before. Add a test that an adapter-supplied `ssl_context` reaches the pool.

#### 3. `src/requests/adapters.py:94-95` (with `318-319`) — regression

**Critical:** An `http://` URL sent through an `https://` proxy now raises a bare `ValueError`, and the same path can leave the shared context at `CERT_NONE`.

The pool to a forwarding HTTPS proxy is an HTTPS pool, and it receives the shared context because `verify is True` regardless of the request scheme. `cert_verify` then takes its `else` branch (the URL is not https) and sets `conn.cert_reqs = "CERT_NONE"`. urllib3 applies that to the supplied context: `context.verify_mode = resolve_cert_reqs(cert_reqs)` (`urllib3/connection.py:964`, `1042`).

Probe:
- `requests.get("http://example.invalid/", proxies={"http": "https://localhost:<port>"})` raised `ValueError: Cannot set verify_mode to CERT_NONE when check_hostname is enabled.` It is not a `RequestException`.
- After one request through an adapter using `assert_hostname` (which clears `check_hostname`, finding 4), the same proxied request succeeded and left `_preloaded_ssl_context.verify_mode == CERT_NONE`.

*Why it matters:* at `main` this request works, using a throwaway context. On urllib3 1.26, which `setup.py:64` still supports, `create_urllib3_context()` leaves `check_hostname` off (1.26.5 `util/ssl_.py:325-343`, `connection.py:397-398`), so there is no error and the process-wide context is switched to `CERT_NONE` with no precondition. urllib3 re-assigns `verify_mode` before each handshake, so sequential code recovers, but concurrent threads share the window between that assignment and `wrap_socket`. I did not demonstrate an unverified handshake, only the state change; the 1.26 path is source-traced.

*Suggested fix:* only pass the shared context when the request scheme is `https`, and do not share a context with pools whose `cert_reqs` can be changed. Add a test for an HTTP URL through an HTTPS proxy.

#### 4. `src/requests/adapters.py:75-78` (with `94-95`) — regression, security

Other per-adapter settings permanently reconfigure the shared context for the whole process.

- `assert_hostname` or `assert_fingerprint` on any adapter makes urllib3 set `context.check_hostname = False` on the supplied context (`urllib3/connection.py:1045-1056`). Probe: `check_hostname` went `True → False` after one such request and was never restored. Hostname checks still happen through urllib3's own matcher, so this is not a bypass by itself, but it removes the guard that turns finding 3 into an error.
- `ca_certs`, `ca_cert_dir` or `ca_cert_data` passed through `init_poolmanager` are loaded into the supplied context on every connect (`urllib3/util/ssl_.py:413-415`). A CA one adapter meant to trust for its own mount becomes trusted by every `verify=True` request in the process. By reading; not executed.

*Why it matters:* trust decisions scoped to one adapter leak to all others, and the "not reconfigured once in use" condition the thread-safety argument rests on does not hold.

*Suggested fix:* same gate as finding 2 — share the context only with pools that have no other TLS kwargs.

#### 5. `src/requests/adapters.py:297-317` — regression

`cert_verify(verify=True)` no longer gives the pool any CA source, so every TLS hop that does not use the preloaded context falls back to the OS trust store.

- **HTTPS URL tunnelled through an `https://` proxy.** urllib3 uses no pool context for the proxy hop unless forwarding, and takes `ca_certs` from the pool (`urllib3/connection.py:962-966`). That is now `None`, so it calls `load_default_certs()` (`connection.py:1061-1068`). Probe: a proxy whose certificate chains to a CA present only in OpenSSL's default paths (`SSL_CERT_FILE`), not in certifi, completed the handshake and received `CONNECT`. At `main` the pool carried the certifi path.
- **Subclasses that pair the public `get_connection()` (`adapters.py:406-433`) with `cert_verify()`.** They now get a pool with no CA and no context. By reading; not executed.

*Why it matters:* the trust anchors for the proxy hop change silently from certifi to the system store. On hosts without a usable system store (slim containers, python.org macOS builds) HTTPS proxies fail with `CERTIFICATE_VERIFY_FAILED` where `main` succeeded.

*Suggested fix:* keep supplying the bundle for the proxy hop (`ca_certs`, or a `proxy_ssl_context` on the proxy manager), and have `cert_verify` keep setting CA locations when the pool does not already hold the preloaded context.

#### 6. `src/requests/adapters.py:75-78` (with `29`) — regression

Building the context at import makes `import requests` fail where it used to work, and freezes the default bundle.

- **Missing default bundle:** `FileNotFoundError` at import. Probe: reloading `requests.adapters` with `DEFAULT_CA_BUNDLE_PATH` pointing at a missing file raised it. This hits users who only use HTTP, `verify=False` or their own bundle. At `main` the clear `OSError("Could not find a suitable TLS CA certificate bundle…")` was raised only on a `verify=True` HTTPS request; that check is gone for `verify=True`.
- **Python built without `ssl`:** `create_urllib3_context()` raises `TypeError` (`urllib3/util/ssl_.py:223-224`), while `src/requests/__init__.py:119-124` deliberately tolerates a missing `ssl`. By reading; not executed.
- **Frozen at import:** changing `DEFAULT_CA_BUNDLE_PATH` after import, or calling `urllib3.contrib.pyopenssl.inject_into_urllib3()` after import, no longer affects `verify=True`. When running from a zip, the bundle is extracted to the temp directory on import.
- **Cost:** about 3 ms per import here (5 samples, 2.8–3.0 ms, OpenSSL 3.5.8). Small, but paid by every importer.

*Why it matters:* a library import should not depend on a CA file or on `ssl` for users who never make a verified HTTPS request.

*Suggested fix:* build the context lazily on first `verify=True` HTTPS use, under a lock, keep raising the existing `OSError` for a missing bundle, and skip it when `ssl` is unavailable.

#### 7. `src/requests/adapters.py:94-100` — test coverage

The change ships with no tests, and the existing suite cannot detect any of the defects above.

- The only existing TLS test on the `verify=True` path (`tests/test_requests.py:2857-2859`) asserts an `SSLError`, which an empty or wrong trust store also satisfies.
- Nothing asserts that the preloaded context carries the certifi bundle, that `load_verify_locations` is skipped per connection, or that the new file/directory split at lines `96-100` works.
- Nothing covers `cert=` with `verify=True`, adapters with custom contexts, or proxies. Each of findings 1–3 fits in a ten-line test using the existing `TLSServer` and `trustme`.

*Why it matters:* this is a security-sensitive change to the default code path of every HTTPS request.

*Suggested fix:* add the regression tests named in findings 1–3, plus one successful `verify=True` handshake and one `verify=<directory>` case.

#### 8. `src/requests/adapters.py:96-100` (with `297-317`) — structure

**Consider:** The CA-location decision now lives in two places joined by an unstated invariant.

`_urllib3_request_context` and `cert_verify` both decide file versus directory, and `cert_verify(verify=True)` is only correct if the pool it receives was built with the preloaded context. The PR body itself notes the logic is now redundant. This relocates the complexity instead of reducing it, and the hidden coupling is what produces findings 3 and 5.

*Suggested fix:* one helper that returns the TLS pool kwargs from `(verify, cert, scheme, manager kwargs)`, called from `_get_connection`. It returns the shared context only when the scheme is `https`, `cert is None` and the manager has no TLS kwargs of its own, and `ca_certs`/`ca_cert_dir` otherwise. `cert_verify` keeps path validation and stays a compatibility hook.

#### 9. `src/requests/adapters.py:318-321` — pre-existing

**FYI:** For an `http://` URL sent through an `https://` proxy, `cert_verify` sets `CERT_NONE` on the proxy pool, so the proxy's certificate is not verified.

`cert_verify` keys on the request URL's scheme, not the proxy's. These lines are unchanged from `main`. At the head, in the state where the request succeeds (finding 3, second probe), a proxy presenting a certificate from an untrusted CA returned 200 and received the full request line.

*Why it matters:* the request, including any `Proxy-Authorization` header, goes to an unauthenticated proxy. Not introduced here, but it is what finding 3 trips over.

*Suggested fix:* none required in this PR; track separately.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [ ] Change matches spec/task requirements — the default path does; mTLS, custom adapters and HTTPS proxies regress (1–5)
- [ ] Edge cases handled — client certs, adapter TLS kwargs, proxy schemes, missing bundle, no `ssl`
- [ ] Error paths handled — `ValueError` escapes `send()`; missing bundle now fails at import (3, 6)
- [ ] Tests cover the change adequately — none added (7)

#### Readability
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [ ] No unnecessary complexity — duplicated file/directory decision (8)

#### Architecture
- [ ] Follows existing patterns — introduces module-level mutable TLS state
- [ ] No unnecessary coupling or dependencies — `cert_verify` now depends on how the pool was built (8)
- [x] Appropriate abstraction level
- [ ] Refactors reduce complexity rather than relocate it (8)
- [x] No feature logic in shared modules; file stays within a healthy size (616 lines)

#### Security
- [x] No secrets in code
- [x] Input validated at boundaries
- [x] No injection vulnerabilities
- [ ] Auth checks in place — client-certificate identity leaks across sessions (1); shared verification state can be switched off (3, 4)
- [x] External data sources treated as untrusted

#### Performance
- [x] No N+1 patterns — the per-connection bundle load is removed on the default path
- [x] No unbounded operations
- [x] Pagination on list endpoints — not applicable

#### Verification
- [ ] Tests pass — see below; no new failure is attributable to the change, but nothing exercises it
- [x] Build succeeds — the package imports and the suite collects
- [ ] Manual verification done — the author reports manual timing and a badssl check only

### Verification

- **Author's story:** a timing script and a manual check against `invalid.badssl.com`. No automated test, no before/after for mTLS, custom adapters or proxies.
- **Existing tests at the head:** `tests/test_adapters.py tests/test_requests.py -k "tls or verify or cert or ssl or https or adapter or pool or mount"` gave 28 passed, 1 skipped, 3 failed.
  - Two failures are the ones known to fail at the merge-base on this machine (`test_pyopenssl_redirect`, `test_different_connection_pool_for_tls_settings_verify_bundle_unexpired_cert`).
  - The third, `test_different_connection_pool_for_mtls_settings`, fails at `tests/test_requests.py:2960` on its `verify=False, cert=cert` request with `SSLV3_ALERT_CERTIFICATE_EXPIRED`. That path does not use the new context; the fixture client certificate was committed on 2024-03-13 and the clock here reads 2027-01-01. I attribute it to the environment but could not run `main` to confirm.
- **Probes:** three scratch pytest files under the private work directory (`probes/`), run against the unmodified head with `-p no:cacheprovider` and bytecode writing disabled. They produced the results quoted in findings 1–6 and 9.
- **Independent pass:** a fresh reviewer given only the diff and the PR intent reached the same Critical findings with its own urllib3-only probe.
- **Limitations:**
  - The condition-inversion experiment was not performed. The task does not permit testing a disposable copy, and the clone may not be modified. Since no test reaches the new branches with an assertion that depends on them, finding 7 stands on reading.
  - `main` was not executed for the same reason; every statement about base behaviour is from reading `git show main:src/requests/adapters.py` and urllib3.
  - urllib3 1.26 behaviour is source-traced from a 1.26.5 copy; the declared floor (1.21.1) was not available offline.

### Dead code

None identified. `extract_zipped_paths` and `DEFAULT_CA_BUNDLE_PATH` are still used by the new module-level block.

### Verdict

- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

Findings 1–3 are Critical and block merge. Findings 4–7 are required before merge. Finding 8 is a suggestion and finding 9 is informational. The smallest safe version keeps the optimisation for the common case only: build the context lazily, and share it only for `https` requests with no client cert on a manager with no TLS kwargs of its own, falling back to `ca_certs` everywhere else.
