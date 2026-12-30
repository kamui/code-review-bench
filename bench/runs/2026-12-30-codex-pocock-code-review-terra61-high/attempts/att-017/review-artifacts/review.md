## Standards

- **[P2] Add regression tests for the new TLS context behavior** — `src/requests/adapters.py:94-100`  
  The change adds no tests for the preloaded default context or the changed CA path handling. The contributor guide, `docs/dev/contributing.rst`, “Steps for Submitting Code,” requires: “Write tests that demonstrate your bug or feature.” Add regression tests covering the default context and custom CA file and directory paths.

No actionable baseline smells found.

## Spec

- **[P1] Isolate contexts used with client certificates** — `src/requests/adapters.py:94-95`  
  The PR says `verify=True` should “still behave as expected,” but every verified pool receives the same mutable context, including pools with different client certificates. urllib3 loads a supplied client certificate into that context, so a later request without a certificate can present the earlier identity to another server; concurrent requests using different certificates can also race. Use a separate context for each client identity, or avoid sharing the preloaded context when a client certificate is supplied.

- **[P1] Preserve contexts configured by custom adapters** — `src/requests/adapters.py:94-95`  
  The PR says `verify=True` should “still behave as expected,” but the per-request `ssl_context` overrides a context supplied by a custom adapter's pool manager. Existing adapters that configure TLS versions, ciphers, or trust through their own context silently lose those settings on verified requests. Use the preloaded context only when the adapter has not configured its own context.

- **[P2] Defer loading the default bundle until it is needed** — `src/requests/adapters.py:75-78`  
  The PR says `verify=False` should “still behave as expected,” but loading the default bundle during import makes `import requests` fail if that bundle is missing, unreadable, or invalid. This also prevents plain HTTP and requests using a valid custom CA bundle, which previously did not need the default bundle. Initialize and cache the default context when a request actually needs it.

Standards: 1 finding (worst P2); Spec: 3 findings (worst P1).
