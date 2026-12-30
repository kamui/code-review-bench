## Review: Avoid reloading root certificates to improve concurrent performance

### Findings

1. **Critical: Isolate client certificates from the shared context** — `src/requests/adapters.py:94-95`

   Every default-verified connection receives the same context, including requests with a client certificate. urllib3 loads that certificate and private key into the supplied context during connection setup. A subsequent request without `cert`, even in another session or to another host, can therefore present the previous identity; concurrent requests with different certificates can also use the wrong identity. Use a separate context for client-certificate configurations, leaving the shared default context free of client credentials, and add coverage for a certificate-bearing request followed by one without a certificate and for different identities.

2. **Critical: Preserve adapter-provided TLS configuration** — `src/requests/adapters.py:94-95`

   The per-request `ssl_context` overrides a context installed in a custom adapter's `PoolManager`. It also causes urllib3 to skip constructing a context from pool settings such as `ssl_version` and TLS minimum or maximum versions. Consequently default-verified requests can ignore an application's trust policy or protocol restrictions, including the documented custom transport adapter pattern. Respect explicitly configured adapter TLS settings and use the preloaded context only when the adapter has no such configuration; cover custom contexts and protocol settings in tests.

3. **Required: Defer loading the default bundle until it is needed** — `src/requests/adapters.py:75-78`

   Loading the default bundle at import makes `import requests` fail if that bundle is missing, unreadable, or invalid. Previously those failures occurred only when a default-verified HTTPS request needed the bundle, so HTTP requests, `verify=False`, and requests using a separate valid CA bundle could still work. Initialize the cached context lazily for the default-verified path and test those unaffected uses when the default bundle cannot be loaded.

### Five-axis assessment

- **Correctness:** The shared context changes client identity handling and overrides custom adapter configuration. The change adds no tests for these paths.
- **Readability and simplicity:** The intent and control flow are understandable; the assumption that a context remains unchanged across connections needs to be reflected in the design.
- **Architecture:** A process-wide context crosses session and adapter boundaries and bypasses adapter-owned TLS policy.
- **Security:** Client identities can carry across requests, and configured trust or protocol constraints can be bypassed as described above.
- **Performance:** Preloading removes repeated default CA bundle loads, the stated goal, but also adds bundle loading to every import. No benchmark was run in this review.

### Verification

- Reviewed the committed range `main...review-head` at clean `review-head` (`4089f3dc65f783beaa53cc032958ab625440d0ac`); status was empty before and after review.
- The PR supplies a concurrency timing example and manual verification suggestion, but no added regression tests or recorded test run.
- A focused selection of 12 existing TLS and environment tests could not run successfully: socket creation was denied (`PermissionError`), resulting in 3 failures and 9 setup errors. These results do not establish a product regression. The packet also identifies two certificate-fixture failures present at the base; those were not included in this selection.
- The condition inversion experiment was not performed: the execution policy does not explicitly permit testing a disposable copy in the private work directory, and the checkout must remain unchanged. Build and manual live-host verification were not performed.
- No dependency changes or newly orphaned code were identified.

### Verdict

**Request changes.** Resolve the client identity, adapter configuration, and import-time regressions before merging.
