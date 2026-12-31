## Review: Avoid reloading root certificates to improve concurrent performance

### Verdict

**Request changes** — The shared TLS context can carry a client identity across sessions and override adapter TLS policy.

### Findings

**Critical:** **Isolate client certificates from the shared context.** `src/requests/adapters.py:95` With `verify=True` and `cert=...`, urllib3 loads the client chain into the module-wide context. A later connection from another session with no `cert` can present that identity if the server requests a client certificate. Separate pool keys still point to the same mutable context. The base used separate contexts for these pools. For client certificates, let urllib3 create a pool-specific context with the default CA bundle. Add a regression test covering a successful verified client-auth connection followed by a fresh session without a certificate. The existing mTLS test succeeds only with `verify=False`.

**Critical:** **Respect the adapter’s TLS context.** `src/requests/adapters.py:94–95` For default verification, the per-request `ssl_context` overrides the context set by `init_poolmanager()` in `connection_pool_kw`. An adapter that enforces a higher minimum TLS version silently loses that restriction. The base supplied CA settings without replacing the context. Check the selected direct or proxy manager for an existing context before setting the shared default. Test that a mounted adapter retains its configured context with `verify=True`.

**Defer CA loading until verified HTTPS needs it.** `src/requests/adapters.py:75–78` A missing or malformed default bundle now raises during `import requests`, preventing even HTTP-only clients and callers with a valid custom bundle from using Requests. The base resolved the default bundle during verified HTTPS handling. Initialize and cache the context on first default verified HTTPS use, retaining zip extraction and reporting load failures at request time. Test import and custom verification with an unavailable default bundle.

### Five-axis assessment

- **Correctness** — The new directory branch uses `ca_cert_dir`. Import-time failure handling regresses when the default bundle is unavailable.
- **Readability** — The comment in `cert_verify` assumes every verified boolean request already has a populated context. Document the conditions for reuse alongside context selection.
- **Architecture** — Keep context selection in the adapter where the selected manager and client certificate are both available. The change adds no dependency.
- **Security** — Both critical issues arise from assigning the same context to every default-verified pool.
- **Performance** — Omitting the default CA path avoids repeated bundle loading on ordinary verified connections. The packet compares verification modes before the change and provides no measured head-versus-base speedup.

### Verification

Verified a clean `review-head` at `4089f3dc65f783beaa53cc032958ab625440d0ac` against `main` at `8dd3b26bf59808de24fd654699f592abf6de581e`. The checkout stayed clean.

Four adapter selection tests passed. The sandbox denied local sockets, blocking four TLS pool tests and two certificate-path fixtures before they could verify behavior. The packet identifies two pre-existing OpenSSL fixture failures on both refs. I ran no build or live-host benchmark. The execution policy permits tests only from the read-only clone, so I skipped condition inversion.
