## Standards

- **Missing regression tests** — `src/requests/adapters.py:94–100`. [Contributor’s Guide, step 3](docs/dev/contributing.rst#L77) calls for tests that fail before the change. The [existing TLS tests](tests/test_requests.py#L2833-L2966) check pool separation and CA files, but they would still pass if every connection reloaded the default bundle or a CA directory was passed as `ca_certs`. Add tests for default context reuse across pools, the absence of redundant CA paths with `verify=True`, and the options selected for CA files and directories.

- **Possible Duplicated Code (judgment call)** — `src/requests/adapters.py:97–100, 314–317`. Both `if not os.path.isdir(verify)` and `if not os.path.isdir(cert_loc)` choose between `ca_certs` and `ca_cert_dir`. This checks each custom path twice and lets pool settings and connection attributes diverge. Centralize the choice in a helper shared by both callers.

## Spec

- **[P1] Isolate client certificates across sessions** — `src/requests/adapters.py:94–95`. The PR calls for “a cached pool with the same settings every time.” Even pools with different `cert` settings now share one context when `verify=True`. urllib3’s `ssl_wrap_socket` calls `load_cert_chain` on that context, so a later session without `cert` can present the previous client’s identity if the server requests it. Use a separate context with the default CA bundle for requests that supply a client certificate.

- **[P1] Keep adapter-specific roots local** — `src/requests/adapters.py:94–95`. The PR expects “all relevant certificates loaded.” urllib3 merges adapter CA settings such as `ca_cert_data` into the pool and loads those roots into the shared context. Unrelated default sessions can then trust certificates issued by an adapter’s private CA. Exclude managers with custom CA settings from context sharing.

- **[P1] Preserve adapter TLS configuration** — `src/requests/adapters.py:95`. The PR specifies “the same settings every time.” The per-request `ssl_context` overrides a custom context supplied by `init_poolmanager`. It also bypasses urllib3’s context creation, where settings such as `ssl_minimum_version` take effect. An adapter can silently lose its TLS version restriction. Only supply the default context when the selected pool or proxy manager has no TLS overrides.

- **[P2] Limit the context to HTTPS destinations** — `src/requests/adapters.py:94–95`. The PR scopes reuse to “If a verified connection is requested.” For HTTP through an HTTPS proxy, `cert_verify` sets `CERT_NONE` on the pool. urllib3 2.8.1 applies that mode to the shared context with hostname checking enabled, raising `ValueError` before the request is sent. Guard this branch with `scheme == "https"`.

- **[P2] Preserve HTTPS proxy trust** — `src/requests/adapters.py:304`. The PR assumes a context “with all relevant certificates loaded is always used.” For HTTPS tunneled through an HTTPS proxy, urllib3 2.8.1 ignores the origin context for the proxy handshake and inherits the pool’s CA paths. Without those paths it reloads OS roots, changing which proxies are trusted when the OS and Requests bundles differ. Preserve the CA paths for this case or supply a separate verified proxy context loaded with Requests’ bundle.

- **[P2] Defer initialization until verified HTTPS needs it** — `src/requests/adapters.py:75–78`. The PR says “`verify=True` and `verify=False` still behave as expected.” A missing default CA file or unavailable SSL module now breaks `import requests` even for HTTP. A packaged default CA directory is also passed as `cafile`, which fails at import. Initialize the context once on demand and retain the distinction between `cafile` and `capath`.

**Verification** — Eight offline tests passed. The sandbox blocked local socket creation for all 18 selected TLS and certificate tests. I checked the connection paths against the installed urllib3 2.8.1 source.

**Summary** — Standards has 2 findings, led by missing regression tests. Spec has 6 findings, led by client certificate reuse across sessions.
