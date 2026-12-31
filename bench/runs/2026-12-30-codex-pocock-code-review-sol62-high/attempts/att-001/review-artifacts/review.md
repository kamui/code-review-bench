## Standards

**Missing regression tests — documented requirement.** [adapters.py:94](src/requests/adapters.py#L94) changes how Requests selects the TLS context without adding tests. [Steps for Submitting Code, step 3](docs/dev/contributing.rst#L77) requires tests that demonstrate the change and fail before the fix. Cover context reuse for `verify=True` and custom CA file and directory handling.

**Possible Duplicated Code — judgment call.** [adapters.py:96](src/requests/adapters.py#L96) uses `if not os.path.isdir(verify)` and [line 312](src/requests/adapters.py#L312) uses `if not os.path.isdir(cert_loc)` to choose between `ca_certs` and `ca_cert_dir`. Extract a shared helper to keep the pool settings and connection attributes consistent.

## Spec

**Client certificates can carry over across sessions.** [adapters.py:95](src/requests/adapters.py#L95) assigns the same mutable context to every `verify=True` pool, including those with `cert=`. The PR assumes “a connection pool using a `SSLContext` with all relevant certificates loaded is always used.” urllib3 loads the client certificate into that shared context. A later connection without `cert=` can present the previous session’s identity. Reserve the shared context for requests without client certificates and give client-authenticated connections their own contexts.

**Default verification overrides custom adapter settings.** The PR says “it isn't necessary to do it on every request.” [adapters.py:94](src/requests/adapters.py#L94) supplies a context on every `verify=True` request, overriding a custom `PoolManager` context. This can bypass TLS version settings like those in the [documented adapter example](docs/user/advanced.rst#L1030). Use the cached context only when the adapter relies on default TLS settings.

**Import now requires a working default CA bundle and TLS backend.** The PR describes the optimization for “If a verified connection is requested”. [adapters.py:75](src/requests/adapters.py#L75) creates the context and loads the bundle during `import requests`. A missing bundle or unavailable TLS backend prevents even HTTP-only callers and callers supplying their own CA file from importing Requests. Initialize the cached context on first use of default HTTPS verification.

All four focused connection-pool tests failed during local TLS server setup with a missing `server_sock` attribute. The findings above rely on source review.

Standards — 2 findings, worst is missing regression tests. Spec — 3 findings, worst is client certificate reuse across sessions.
