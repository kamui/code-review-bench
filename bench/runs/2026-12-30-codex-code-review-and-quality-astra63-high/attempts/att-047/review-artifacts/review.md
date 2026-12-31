## Review: Avoid reloading root certificates to improve concurrent performance

### Context

Requests #6667 reuses a preloaded SSL context to avoid parsing the default CA bundle on each new connection. The optimization works for the default path, but `verify=True` alone does not establish that two connections can safely share TLS state.

### Findings

The first six items are regressions against `main`.

**Critical:** `src/requests/adapters.py:94–109` **Isolate client certificates from the shared context.** With `verify=True` and `cert=`, urllib3 loads the client chain into `_preloaded_ssl_context`. Separate pool keys still point to that same object. A later connection from another session with no `cert` can present the previous client’s identity if the server requests it. Use an isolated context with the default CA bundle whenever client credentials are configured. Extend `tests/test_requests.py:2929–2966` to check a fresh anonymous connection after a verified client-authenticated one.

**Critical:** `src/requests/adapters.py:94–95` **Keep adapter-specific trust roots private.** An adapter can set `ca_cert_dir` on its pool manager without supplying an `ssl_context`. The new request options combine that directory with the global context, so urllib3 loads the adapter’s roots into a trust store also used by unrelated sessions. Those sessions can then accept certificates issued by a private CA they never configured. Check the selected manager’s CA options before sharing a context. Use an isolated context for additional roots and test that a separate default session still rejects a chain signed by that CA.

`src/requests/adapters.py:94–95` **Preserve custom adapter TLS settings.** `_get_connection()` passes this per-request `ssl_context` to both direct and proxy managers. It overrides a context configured by `init_poolmanager()` or `proxy_manager_for()` and bypasses context creation with the `ssl_version` setting documented in `docs/user/advanced.rst:1016–1033`. A mounted adapter can silently lose its protocol restrictions. Select the manager first and use the cached context only for default TLS settings. Test that a supplied context survives pool selection on both paths.

`src/requests/adapters.py:75` **Keep HTTP usable without an SSL backend.** `src/requests/__init__.py:117–136` allows import to continue when Python lacks `ssl` and the optional fallback is unavailable. Calling `create_urllib3_context()` unconditionally while importing `adapters` now fails on those installations before any HTTP request can run. Defer context creation until verified HTTPS needs it and test importing Requests without an SSL backend.

`src/requests/adapters.py:76–78` **Defer loading the default CA bundle until it is needed.** A missing, unreadable or malformed default bundle now breaks `import requests` before a caller can supply `verify` or `Session.merge_environment_settings()` can apply `REQUESTS_CA_BUNDLE`. The base only opened that bundle for default verified HTTPS. Initialize the cache once on first use, synchronize concurrent initialization and keep failures local to requests that need the default bundle. Test that an explicit valid bundle still works when the default is missing.

`src/requests/adapters.py:76–78` **Preserve default CA directory support.** The positional argument to `load_verify_locations()` is `cafile`. A distribution that sets `certs.where()` to a hashed CA directory now gets a load error. The base checked the extracted path and used `ca_cert_dir` for directories. After ZIP extraction, pass directories as `capath` and files as `cafile`. Cover both forms of the packaged default.

**Consider:** `src/requests/adapters.py:300–304` **Test the intended reduction in CA loads.** The existing pool tests check verification outcomes and pool counts. They do not check how often new connections reload the default bundle. Count `load_verify_locations()` calls across two fresh default HTTPS connections with a controlled context. Assert one initial load and no reload, without a timing threshold.

### Five-axis assessment

| Axis | Assessment |
| --- | --- |
| Correctness | Explicit CA directory paths now use the right pool option. Import failures and packaged CA directories need fixes. |
| Readability | The private name is clear. The comment in `cert_verify()` assumes `verify=True` always means the default context. |
| Architecture | Cache selection happens before the adapter chooses the pool manager that owns the TLS settings. |
| Security | Sharing a mutable context can transfer client identity and trust across sessions. |
| Performance | The default path avoids repeated CA loads by moving the work to import time. The packet profiles the original cost but gives no before-and-after measurement for this head. |

### Verification

- `git status --short` was empty before and after testing. `git rev-parse HEAD` matched `review-head` at `4089f3dc65f783beaa53cc032958ab625440d0ac`. The merge-base was `8dd3b26bf59808de24fd654699f592abf6de581e`. `git diff --check main...review-head` passed.
- Two focused pytest selections yielded 20 passes, 4 failures and 15 setup errors. The sandbox denied socket creation in all 19 unsuccessful cases, before TLS verification. The packet identifies two pre-existing OpenSSL fixture failures involving missing authority key identifiers. This run did not reach those checks.
- I reviewed the TLS behavior statically. The PR changes no tests. I did not run a build or live benchmark. I skipped condition inversion because the checkout was read-only and the execution policy did not permit testing a disposable copy.

### Verdict

**Request changes** before merging. Restrict reuse to connections with default TLS settings and no client credentials, and preserve request-time loading for the default trust store.
