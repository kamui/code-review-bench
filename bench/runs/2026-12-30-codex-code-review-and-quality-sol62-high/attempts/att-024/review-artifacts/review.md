## Review: Avoid reloading root certificates to improve concurrent performance

### Context

Requests #6667 reuses a preloaded TLS context to avoid loading the default CA bundle on each new verified connection. I reviewed `main...review-head` at clean `review-head` (`4089f3dc65f783beaa53cc032958ab625440d0ac`). All four findings are specific to this change.

### Findings

**Critical:** `src/requests/adapters.py:95` **Isolate client certificates from the shared context.** With `verify=True` and `cert=`, urllib3 calls `load_cert_chain()` on the module-wide context. A later connection from a different session without `cert=` can present the previous caller’s identity if the server requests a client certificate. Separate pool keys still point to the same context. Use a fresh context with the default roots for client-certificate requests. Add a regression test for a verified request with a client certificate followed by one without it in another session.

**Critical:** `src/requests/adapters.py:95` **Preserve the adapter’s TLS policy.** For `verify=True`, urllib3 merges this request-level `ssl_context` over the manager’s configured context. An adapter that sets a minimum TLS version or restricts ciphers through `init_poolmanager()` silently loses those restrictions. urllib3 also skips its version-based context construction when given a context. Select the direct or proxy manager first. Use the cached context only for default TLS settings and preserve the previous CA-loading path for customized managers. Test that an adapter-supplied context reaches the pool.

`src/requests/adapters.py:75` **Defer default CA loading until verified HTTPS needs it.** A missing or unreadable default bundle now raises during `import requests`, breaking HTTP, `verify=False` and explicit CA bundles. Context creation also fails on Python builds without SSL or a working fallback. The base deferred this work until a request needed it. Cache the context on first use by an eligible HTTPS request and preserve the request-time error for an invalid default bundle. Test import and custom verification with the default bundle unavailable.

`src/requests/adapters.py:94` **Add a regression test for the optimization.** The existing pool tests check pool separation and handshake outcomes. They can still pass if every new connection reloads the default roots. Use a spy on `load_verify_locations()` across fresh default HTTPS connections in separate sessions. Assert that the default bundle loads once and that explicit CA files and directories use their own settings.

### Five-axis assessment

- **Correctness** — The explicit CA directory now uses `ca_cert_dir`. Eager initialization expands the impact of default bundle errors to every import.
- **Readability** — The private name and comment explain the optimization. The comment assumes every default-verified connection can use the same context.
- **Architecture** — Pool selection has access to the manager and client certificate needed to decide whether reuse is safe. The change adds no dependencies.
- **Security** — Client identity can cross session boundaries, and request options can override adapter TLS policy.
- **Performance** — The default path avoids repeated CA parsing. Import now incurs that cost even for HTTP-only callers. The packet provides baseline timings without a measured head comparison.

### Verification

The checkout was clean before and after testing. `git diff --check main...review-head` passed. Eleven focused tests passed, including SSL diagnostics, zip extraction and adapter selection. The sandbox denied socket creation in all four TLS pool tests, and eight environment-bundle cases errored during fixture setup. These runs provide no handshake evidence. The packet records two pre-existing certificate failures on both refs. The execution policy permits pytest only from the read-only clone, so I skipped condition inversion. Build and concurrent performance remain unverified.

### Verdict

**Request changes** — Isolate client identities, honor adapter TLS settings, defer default bundle loading and cover reuse before merging.
