# Review: psf/requests#6667 — Avoid reloading root certificates to improve concurrent performance

**Verdict: Request changes**

**Reviewed ref:** `review-head` at `4089f3dc65f783beaa53cc032958ab625440d0ac`, compared with merge-base `8dd3b26bf59808de24fd654699f592abf6de581e`. `git status --short` was empty before probes and tests, and the tree is unchanged after them (`d1febc2d`).

The optimisation works: with `verify=True`, five fresh sessions went from 5 `load_verify_locations()` calls to 0, plus one at import. However, the single process-wide `SSLContext` is handed to every `verify=True` pool, including pools that change it or that need a different one. That leaks client certificates between sessions and overrides adapter TLS configuration. Both are regressions, and I reproduced both against the merge-base.

## Findings

All findings are regressions introduced by this change unless labelled otherwise.

### Correctness and security

**Critical:** `src/requests/adapters.py:94-109` — A client certificate used on one request is presented to unrelated servers by later requests. When `cert=` is set, `pool_kwargs` carries both `cert_file` and the shared `_preloaded_ssl_context`. urllib3's `ssl_wrap_socket()` then calls `context.load_cert_chain(certfile, keyfile)` on that shared object, and the certificate stays there for the life of the process. In my probe, session 1 called server A with `cert=alice`, then a separate session called server B with no `cert`. At the merge-base, server B saw no client certificate. At head, server B saw `alice`. This discloses client identity and can authenticate a request the caller meant to be anonymous. Two threads using different certificates also race on the same context. Fix: never use the shared context when `client_cert` is set. Let urllib3 build a per-connection context (with `ca_certs` set to the default bundle), or build a dedicated one.

**Critical:** `src/requests/adapters.py:94-95` — Adapters that configure TLS through `init_poolmanager()` have that configuration silently replaced. The per-request `ssl_context` overrides the one in the `PoolManager` when kwargs are merged, and urllib3 ignores `ssl_version` and the min/max version settings once a context is supplied. I reproduced two cases. (1) The adapter pattern documented in `docs/user/advanced.rst:1027-1033`, using `ssl_version=PROTOCOL_TLSv1_2`, negotiated TLSv1.2 at the merge-base and TLSv1.3 at head, so the pin is ignored without an error. (2) An adapter passing an `ssl_context` that trusts a private CA returned 200 at the merge-base and fails with `CERTIFICATE_VERIFY_FAILED` at head. A context that is stricter than the default (ciphers, minimum version, pinned roots) is silently loosened the same way. Fix: inject the shared context only when the pool manager's `connection_pool_kw` has no `ssl_context`, `ssl_version`, `ssl_minimum_version` or `ssl_maximum_version`. That decision needs access to the adapter, so it belongs in `_get_connection()` or an adapter method rather than a free function.

`src/requests/adapters.py:300-317` — HTTPS proxies are no longer verified against the Requests CA bundle. For a CONNECT tunnel, urllib3's `_connect_tls_proxy()` does not use the pool's `ssl_context`. It builds a new context from the connection's `ca_certs`/`ca_cert_dir`. Because `cert_verify()` no longer sets those for `verify=True`, urllib3 falls back to the operating system's trust store. With a proxy certificate signed by a CA in the default bundle, the merge-base completed the proxy handshake and sent `CONNECT`, while head fails with `ProxyError ... CERTIFICATE_VERIFY_FAILED`. Hosts with no system store will fail for every HTTPS proxy, and elsewhere the trusted roots change silently. Fix: keep setting `ca_certs` to the default bundle when the request goes through an HTTPS proxy, or pass a preloaded context as `proxy_ssl_context` when the proxy manager is created.

`src/requests/adapters.py:75-78` — Loading the bundle at module scope turns two request-time conditions into `import requests` failures. (1) On a Python built without `ssl`, `create_urllib3_context()` raises `TypeError: Can't create an SSLContext object without an ssl module`. The merge-base imports fine, and `requests/__init__.py` explicitly handles `ssl = None`, so plain-HTTP use is broken. (2) If the certifi bundle is missing (a common packaging mistake in frozen apps), import dies with a bare `FileNotFoundError: [Errno 2] No such file or directory`. Before, only `verify=True` HTTPS requests failed, with an `OSError` naming the bad path, and `verify=False` or a custom bundle still worked. I reproduced both. Fix: create the context lazily on first `verify=True` use behind a lock, and keep the old "Could not find a suitable TLS CA certificate bundle" error for the default path.

`src/requests/adapters.py:94-95` — Adapters that override `cert_verify()` to turn verification off now crash. `cert_verify()` is documented as exposed for subclassing. An override that calls `super().cert_verify(conn, url, False, cert)` returned 200 at the merge-base. At head it raises an unwrapped `ValueError: Cannot set verify_mode to CERT_NONE when check_hostname is enabled`, because the pool already holds the shared context and urllib3 sets `verify_mode` on it. This also shows that per-connection settings are being written to a process-wide object. Fix: have the `CERT_NONE` branch of `cert_verify()` remove the shared context from the pool, or choose the context after `cert_verify()` has run. Overrides that set `conn.cert_reqs` directly need the second option.

`src/requests/adapters.py:94` — The change adds no tests, and the existing suite does not detect any of the regressions above. The author said they could not see which certificates a context had loaded, but behaviour can be tested through the existing `TLSServer` helper and its `getpeercert()`. Please add: (a) a request with `cert=` followed by one without it from another session, asserting the second server sees no client certificate; (b) an `init_poolmanager()` adapter with a custom `ssl_context`, and one with `ssl_version`, asserting each is honoured; (c) an HTTPS proxy signed by the default bundle; (d) `import requests` with `ssl` unavailable; (e) repeated `verify=True` requests that do not call `load_verify_locations()` again, which is the point of this PR.

### Architecture and readability

**Optional:** `src/requests/adapters.py:304-317` — `cert_verify(verify=True)` no longer resets a pool's trust settings. Calling it with a custom path and then with `True` on the same pool leaves `conn.ca_certs` pointing at the custom bundle, where the merge-base restored the default. The built-in `send()` avoids this because its pools are keyed by TLS settings, so only subclasses that supply their own pools are exposed. Those same pools also get `ca_certs=None` for `verify=True`, and so use the system trust store. Consider setting the default bundle whenever the pool does not carry the shared context, and otherwise clearing both attributes.

**Nit:** `src/requests/adapters.py:96-100` — The file-or-directory choice between `ca_certs` and `ca_cert_dir` now exists here and in `cert_verify()` (lines 314-317). A small helper returning the right keyword would keep the two in step. Passing directories as `ca_cert_dir` in the pool key is itself a correct improvement.

**FYI** `src/requests/adapters.py:75` — The pull-request description predates the final design. It says `_urllib3_request_context()` already supplies a loaded context and never mentions the new module-level one. Updating it, and adding an entry under `dev` in `HISTORY.md`, would help anyone tracing TLS behaviour changes later.

## Five-axis summary

| Axis | Result |
| --- | --- |
| Correctness | Fails: adapter TLS settings, HTTPS proxies, `cert_verify()` overrides and import without `ssl` all regress. |
| Readability | Good. Names and comments are clear, with minor duplication. |
| Architecture | The shared context is a sound idea, but it is applied without checking whether the pool changes it or already has its own. |
| Security | Fails: client certificates leak across sessions, and custom TLS policy is silently dropped. |
| Performance | Goal met for `verify=True`. `verify="<path>"` still loads once per connection, as before. Preloading took about 3 ms at import on this machine (OpenSSL 3.5.8). |

Change size is good: one file, +28/−18, one logical change. No dependencies were added, and I found no newly dead code.

## Verification

- **Probes:** I ran a scratch pytest file in the private work directory that exercised the merge-base and head `adapters.py` against local TLS servers with freshly generated certificates. Installed urllib3 is 2.8.0 on Python 3.13; I did not test other supported urllib3 versions.
- **Existing tests at head:** `tests/test_requests.py` and `tests/test_adapters.py` gave 323 passed, 5 failed, 1 skipped, 1 xfailed.
- **Those 5 failures are pre-existing:** each also fails at the merge-base with the same error. They are `test_pyopenssl_redirect`, `test_different_connection_pool_for_tls_settings_verify_bundle_unexpired_cert`, `test_auth_is_stripped_on_http_downgrade`, `test_different_connection_pool_for_mtls_settings` and `test_redirecting_to_bad_url[http://localhost:-1-InvalidURL]`. The first four are TLS fixture-certificate problems. As a result, the suite's only mTLS test gives no signal here.
- **Not done:** the skill's condition-inversion experiment, because the task does not explicitly permit mutating a disposable copy. I also did not reproduce the author's timings, which need a live host, or exercise the concurrent two-certificate race, which I inferred from the code.
- **Author's evidence:** profiling and a manual `invalid.badssl.com` check. Neither covers client certificates, custom adapters or HTTPS proxies.

## Merge recommendation

**Request changes.** The two Critical findings block the merge, and the unprefixed findings should be fixed with it. A lazily created shared context, used only when `verify is True`, no client certificate is set and the adapter has no TLS configuration of its own, would keep the speed-up for the common case and resolve both Critical findings. The HTTPS proxy and `cert_verify()` override cases need their own handling.
