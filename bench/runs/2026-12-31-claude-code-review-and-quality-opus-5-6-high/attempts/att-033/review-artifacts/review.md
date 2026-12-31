## Review: psf/requests#6667 — Avoid reloading root certificates to improve concurrent performance

**Verdict: Request changes.** The performance goal is sound and the fast path works, but sharing one mutable `SSLContext` across the whole process introduces two security regressions and breaks several supported configurations.

**Reviewed ref:** `review-head` at `4089f3dc65f783beaa53cc032958ab625440d0ac`, against `main` at `8dd3b26bf59808de24fd654699f592abf6de581e`. `git status --short` was empty and `HEAD` matched the PR head before testing; both were unchanged afterwards.

### Findings

Findings 1-6 are regressions introduced by this change; 7 and 8 concern its test coverage and structure. Each behavioural claim was reproduced on the head and compared with the merge-base code, except where the text says it follows from the code.

#### 1

**Critical:** `src/requests/adapters.py:94-95` — A client certificate used on one request is offered to every later `verify=True` host in the process that asks for one.

The same `_preloaded_ssl_context` goes into every `verify=True` pool, including pools that also carry `cert_file`/`key_file`. urllib3's `ssl_wrap_socket()` calls `context.load_cert_chain(certfile, keyfile)` on the context it is given, so the client identity is written into the module global and stays there. In my probe, `requests.get(A, cert=alice)` followed by a separate `requests.get(B)` with no `cert` made server B receive alice's certificate; on the merge-base B receives none. With two identities in concurrent use, 368 of about 4,800 logged connections reached a server with the other identity's certificate (0 on the merge-base). This discloses client identity to unrelated servers and can authenticate a request as the wrong principal.

*Suggested fix:* Never pass the shared context to a pool that has a client certificate. When `client_cert is not None`, leave `ssl_context` unset and pass the default bundle as `ca_certs`, so urllib3 builds a private context.

#### 2

**Critical:** `src/requests/adapters.py:94-95` — Certificate verification can be switched off for unrelated concurrent requests.

urllib3 also writes `context.verify_mode` and `context.check_hostname` on each connect. Those were per-connection contexts before; now they are process-wide. An adapter configured with `assert_hostname=False` permanently sets `check_hostname = False` on the global. After that, any connection whose pool has `cert_reqs = "CERT_NONE"` sets the global `verify_mode` to `CERT_NONE`, and `cert_verify()` does exactly that for an `http://` URL sent through an `https://` proxy. A `verify=True` request on another thread that wraps its socket in that window skips verification. I ran that combination for 8 seconds: 261 of 2,995 `verify=True` requests to a server with an untrusted certificate succeeded, against 0 of 2,490 on the merge-base. It needs that mix of traffic in one process, but the failure is silent. This is the reconfiguration-after-use case that `tiran` warned about in the PR conversation.

*Suggested fix:* Share the context only between pools that cannot reconfigure it: `https` target, `CERT_REQUIRED`, no client certificate, and no adapter-level TLS options. Caching one context per adapter and TLS configuration, instead of one module global, would also contain this and the previous finding.

#### 3

`src/requests/adapters.py:94-95` — TLS settings from custom adapters are silently ignored when `verify=True`.

`pool_kwargs` overrides the `PoolManager`'s own `connection_pool_kw`, so an `ssl_context` passed through `init_poolmanager()` is replaced by the global one. `ssl_version` and `ssl_maximum_version` are ignored too, because urllib3 only uses them when it builds the context itself. Subclassing `init_poolmanager()` is the documented extension point; `docs/user/advanced.rst` ("Example: Specific SSL Version") shows this recipe. In my probes, an adapter with a custom context trusting a private CA fails with `SSLError`, and adapters pinned to TLS 1.2 negotiate TLS 1.3. All of these work on the merge-base. From the code, custom ciphers and client certificates loaded into a custom context are lost the same way.

*Suggested fix:* Inject the preloaded context only when the pool manager has no TLS configuration of its own, for example by checking `poolmanager.connection_pool_kw` for `ssl_context` and the other `ssl_*`/`assert_*` keys in `_get_connection()`. Add a regression test for the documented recipe.

#### 4

`src/requests/adapters.py:94-95` — `http://` URLs through an `https://` proxy now crash with a bare `ValueError`.

`verify is True` attaches the shared context whatever the URL scheme. For an `http://` target through an HTTPS proxy, the pool is an `HTTPSConnectionPool` to the proxy, and `cert_verify()` takes its `else` branch and sets `conn.cert_reqs = "CERT_NONE"`. urllib3 then assigns `CERT_NONE` to a context that has `check_hostname` enabled, which raises `ValueError: Cannot set verify_mode to CERT_NONE when check_hostname is enabled.` A default `requests.get("http://…", proxies={"http": "https://proxy"})` fails this way on the head and succeeds on the merge-base. The exception is not a `RequestException`, so callers' error handling misses it. Adapters that override `cert_verify()` to force `verify=False` fail identically.

*Suggested fix:* Attach the shared context only when the request scheme is `https`, and keep `cert_reqs` and `ssl_context` consistent by deciding both in one place. (Not verifying the proxy's certificate for `http://` targets is pre-existing behaviour and a separate question.)

#### 5

`src/requests/adapters.py:300-317` — With `verify=True`, some connections now trust the operating system's CA store instead of the certifi bundle.

`cert_verify()` no longer sets `conn.ca_certs` for `verify=True`, on the assumption that the connection already uses the preloaded context. Two paths break that assumption. (1) For an `https://` URL through an `https://` proxy, urllib3 does not use the pool's `ssl_context` for the proxy handshake; it builds a new context from `ca_certs`, which is now `None`, and calls `load_default_certs()`. (2) Adapters with their own `send()` that call the public `get_connection()` and then `cert_verify()` get a pool without the context. In both probes a server trusted only by the configured bundle failed with `CERTIFICATE_VERIFY_FAILED`; both pass on the merge-base. The reverse also follows: a CA present only in the OS store is now accepted. This is the behaviour `sigmavirus24` called critical in the review thread, still missing on these paths.

*Suggested fix:* Keep assigning `conn.ca_certs = extract_zipped_paths(DEFAULT_CA_BUNDLE_PATH)` unless the pool really holds the preloaded context and is not tunnelling through an HTTPS proxy. That keeps the fast path for the common case.

#### 6

`src/requests/adapters.py:75-78` — `import requests` now fails when `ssl` is unavailable or the CA bundle is missing.

The context is built at import time with no guard. On a Python without `ssl`, `create_urllib3_context()` raises `TypeError: Can't create an SSLContext object without an ssl module`, although `requests/__init__.py` explicitly handles a missing `ssl`. If the bundle path does not exist, import raises `FileNotFoundError: [Errno 2] No such file or directory` with no path in the message. On the merge-base both imports succeed: plain HTTP, `verify=False` and `verify="/my/ca.pem"` do not need the default bundle, and a missing bundle gives a clear `OSError` naming the path at request time. That clear error is no longer reachable for the default bundle.

*Suggested fix:* Build the context lazily on first `verify=True` HTTPS use, behind a lock or cached function, and keep the "Could not find a suitable TLS CA certificate bundle" check there. This also avoids charging the load cost to programs that never make an HTTPS request.

#### 7

`src/requests/adapters.py:94-100` — The change ships with no tests, and the suite does not notice any of the regressions above.

The suite gives the same result on the head and on the merge-base code. No test references the shared context, a custom `ssl_context` adapter, client-certificate isolation, or a working HTTPS proxy. The author said in the review thread that they could not find a way to inspect this. It can be tested through behaviour: a `trustme` CA (already used in `tests/conftest.py`) and a local TLS server that records `getpeercert()` were enough for every probe in this review.

*Suggested fix:* Add tests for: no client certificate sent after an earlier `cert=` request; a custom `ssl_context` and `ssl_version` adapter being honoured; `http://` and `https://` targets through an HTTPS proxy; `verify=<directory>`; and no `load_verify_locations()` call per connection for `verify=True`.

#### 8

**Optional:** `src/requests/adapters.py:96-100` — The file-or-directory choice for `verify` now exists twice.

`_urllib3_request_context()` and `cert_verify()` (lines 304-317) both map `verify` to `ca_certs` or `ca_cert_dir`, and the author notes that one is redundant. Splitting TLS setup across the two functions is also what lets them disagree in findings 4 and 5.

*Suggested fix:* Extract one helper that maps `verify` to TLS pool arguments and have both callers use it.

### Five-axis summary

| Axis | Assessment |
| --- | --- |
| Correctness | HTTPS proxies, custom adapters and import without `ssl` or a bundle regress (3-6). `verify=<directory>` is a real improvement: it failed with `IsADirectoryError` on the merge-base and works on the head. |
| Readability | Small and easy to follow. The duplicated `verify` mapping is the only concern (8). |
| Architecture | A module-global mutable object replaces per-connection state, although urllib3 mutates the context on every connect. This is the root cause of 1-4. |
| Security | Client identity leaks between hosts (1) and verification can be bypassed under concurrency (2). |
| Performance | The goal is met for the common case: 10 sequential `verify=True` requests made 0 `load_verify_locations()` calls, down from 10. Wall-clock gains were not measured. |

### Verification

- **Test suite:** 585 passed, 5 failed, 15 skipped, 1 xfailed on both the head and the merge-base code, with the same five failures. None is attributable to this change.
  - The two known fixture failures: `test_pyopenssl_redirect` and `test_different_connection_pool_for_tls_settings_verify_bundle_unexpired_cert`.
  - Three more: `test_auth_is_stripped_on_http_downgrade` (same missing Authority Key Identifier), `test_redirecting_to_bad_url[http://localhost:-1-InvalidURL]` (`InvalidURL` not raised), and `test_different_connection_pool_for_mtls_settings` (certificate-expired alert). The last is the only mTLS test, so mTLS has no working coverage here.
- **Probes:** pytest files in the private work directory, using local TLS servers and a generated CA in place of the certifi bundle. Environment: Python 3.13.15, OpenSSL 3.5.8, urllib3 2.8.0. Other urllib3 versions in the supported range (`>=1.21.1,<3`) were not tested.
- **Merge-base comparison:** the merge-base `adapters.py`, the only changed file, was loaded through an import hook; the clone was not modified.
- **Condition inversion:** not performed, because the task does not explicitly permit mutating a disposable copy. Finding 7 rests on the identical suite results and on reading the tests.
- **Author's verification:** the PR reports timings and a manual check against `invalid.badssl.com`. It does not cover client certificates, proxies or custom adapters.

### Merge recommendation

**Request changes.** Findings 1 and 2 block the merge, and 3-7 should be addressed before it. Restricting the shared context to plain `https` requests with no client certificate, no HTTPS proxy and no adapter-level TLS options, and building it lazily, would resolve 1-6 while keeping the speed-up for the common case. The exception is an adapter that overrides `cert_verify()` to disable verification (4), which needs its own handling.
