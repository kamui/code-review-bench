## Review: Avoid reloading root certificates to improve concurrent performance (#6667)

### Context

Reviewed `main...review-head` from `8dd3b26bf59808de24fd654699f592abf6de581e` to `4089f3dc65f783beaa53cc032958ab625440d0ac`. The default HTTPS path avoids repeated CA loads, but the shared context also carries mutable credentials and trust settings across sessions.

### Security and correctness regressions

**Critical:** `src/requests/adapters.py:94–105` **Isolate client certificates from the default context.** With `verify=True` and `cert=`, urllib3 calls `load_cert_chain()` on the shared context before the handshake. A later request from a fresh `Session` that omits `cert` can present the first caller’s identity if the server requests it. Separate pool keys still reference the same object. Use an isolated context with Requests’ default roots for client authentication. Test two verified sessions in sequence and assert that only the first presents a certificate.

**Critical:** `src/requests/adapters.py:94–95` **Keep adapter-specific roots out of global trust.** An adapter can pass `ca_cert_data` or `ca_cert_dir` through `init_poolmanager()`. Those settings survive the pool option merge, and urllib3 calls `load_verify_locations()` on the shared context. A private CA configured for one adapter can then authenticate servers for unrelated sessions. Exclude pools with custom trust settings from context reuse. Test that a CA trusted by one adapter remains untrusted by a fresh default session.

`src/requests/adapters.py:94–95` **Preserve the adapter’s TLS policy.** The per-request `ssl_context` overrides a context supplied by `init_poolmanager()` or `proxy_manager_for()`. With a context already supplied, urllib3 also skips the creation step that applies TLS version bounds. An adapter requiring TLS 1.3 can silently lose that restriction. Select the manager before choosing the context. Use the cache only for default TLS settings and retain the previous CA handling for customized connections.

`src/requests/adapters.py:297–304` **Preserve the CA bundle for HTTPS proxy tunnels.** For HTTPS over an HTTPS proxy without an explicit proxy context, urllib3 creates a separate context for the outer CONNECT connection. Removing `conn.ca_certs` leaves that handshake to load OS roots. The proxy can now pass or fail verification against a different trust store than Requests used on `main`. Keep the previous CA path for this route or configure a separate proxy context with the same roots. Test with distinct system and Requests trust stores.

`src/requests/adapters.py:94–95` **Restrict the cached origin context to HTTPS URLs.** For an HTTP URL forwarded through an HTTPS proxy, `verify=True` now supplies a context with hostname checking enabled. `cert_verify()` already sets `CERT_NONE` for HTTP at lines 318–321. Applying that mode to the new context raises `ValueError` in Python’s SSL implementation before the proxy handshake. Check the destination scheme before attaching the context and cover HTTP forwarding through an HTTPS proxy.

### Architecture, readability and error handling

`src/requests/adapters.py:75–78` **Defer default trust loading until it is needed.** `import requests` now creates an SSL context and opens the default bundle unconditionally. A Python build without SSL can no longer use plain HTTP. An unreadable or missing default bundle also prevents callers from supplying a valid `verify` path. Initialize the context once under a lock on the first eligible HTTPS request. Keep zip extraction and report bundle errors at request time.

`src/requests/adapters.py:76–78` **Handle packaged default CA directories.** The positional argument to `load_verify_locations()` is a file. A distributor whose `certs.where()` returns a CA directory previously reached `conn.ca_cert_dir` on `main`. The new preload tries to open that directory as a file and fails during import. Use one helper to classify the resolved path for the preload and explicit paths at lines 96–100 and 314–317. Pass directories as `capath` and files as `cafile`.

### Performance and coverage

**Consider:** `src/requests/adapters.py:94–100` **Test the optimization without a timing threshold.** The existing pool tests check verification outcomes and pool counts without checking how often new connections load the default roots. The mTLS test supplies the same certificate twice and only succeeds with `verify=False`. Count default bundle loads across two fresh verified connections and check that explicit CA files and directories stay on their own paths.

### Verification

- Confirmed clean `review-head` at `4089f3dc65f783beaa53cc032958ab625440d0ac` before and after testing. `git diff --check` passed. Only `src/requests/adapters.py` changed.
- Traced the TLS paths through the installed urllib3 2.8.1, including `poolmanager.py:411–421`, `connection.py:969–1117` and `util/ssl_.py:407–437`. The findings come from source review.
- Focused pytest runs totaled 18 passed, 1 skipped, 4 failed and 14 setup errors. The sandbox denied socket creation for local servers, blocking all 18 affected cases before TLS verification.
- The packet identifies pre-existing “Missing Authority Key Identifier” failures in `test_pyopenssl_redirect` and `test_different_connection_pool_for_tls_settings_verify_bundle_unexpired_cert`. This run stopped earlier and provides no new evidence about those failures.
- Condition inversion was unavailable because the checkout was read-only and testing a disposable copy was not authorized. No build or live concurrency benchmark was run. The packet profiles the original bottleneck without a measured before-and-after comparison for this head.

### Verdict

**Request changes** — Limit reuse to connections with default TLS settings and add regression coverage for credential isolation, adapter policy and proxy verification before merging.
