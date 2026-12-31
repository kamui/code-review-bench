## Standards

**Missing regression tests · Documented standard · Highest priority** · `src/requests/adapters.py:94–100, 304–317` — [Step 3 of the contribution checklist](docs/dev/contributing.rst#L77) requires tests that demonstrate the change and fail before the fix. The patch changes only `adapters.py`. Existing tests check certificate outcomes and pool counts, so they can pass even if every connection reloads the default bundle. Add tests that verify default context reuse without per-connection CA paths and check that a custom directory selects `ca_cert_dir` while a file selects `ca_certs`.

**Possible Duplicated Code · Judgment call** · `src/requests/adapters.py:96–100, 314–317` — Both `if not os.path.isdir(verify):` and `if not os.path.isdir(cert_loc):` choose between `ca_certs` and `ca_cert_dir` for the same request. This repeats a filesystem check and lets pool selection and connection configuration drift apart. Consider resolving the CA path once and using the result in both places while preserving the `cert_verify` subclass hook.

## Spec

**P1 · Client identities can cross sessions** · `src/requests/adapters.py:94–95` — The PR calls for “a cached pool with the same settings every time”. urllib3’s `ssl_wrap_socket()` calls `load_cert_chain()` on the supplied context. A verified request with `cert=` now installs that identity on the global context, so even a separate session without `cert=` can present it later. Use isolated contexts for client authentication and retain default CA loading there.

**P1 · Adapter-specific roots can become global** · `src/requests/adapters.py:94–95` — The PR describes a context with “all relevant certificates loaded”. A manager’s `ca_cert_data` or `ca_cert_dir` survives the pool settings merge. urllib3 loads those roots into the shared context, extending trust to unrelated sessions. Exclude custom CA configurations from context reuse.

**P1 · Custom TLS settings are ignored** · `src/requests/adapters.py:94–95` — The PR asks us to check that “`verify=True` and `verify=False` still behave as expected”. The new pool arguments overwrite a manager’s `ssl_context`. Supplying a context also bypasses urllib3’s handling of TLS version settings, including the [documented adapter pattern](docs/user/advanced.rst#L1016-L1033). Preserve custom manager settings and apply the optimization only to default configurations.

**P2 · Import now requires a working default TLS configuration** · `src/requests/adapters.py:75–78` — The PR says “When cert validation isn't needed, these calls are skipped”. The unconditional load can prevent even HTTP, `verify=False`, and custom-bundle users from importing Requests when the default bundle or SSL support is unavailable. It also treats a packaged CA directory as a file. Initialize the context once on first use for default verified HTTPS and pass `capath` for CA directories.

**P2 · HTTP through an HTTPS proxy can fail** · `src/requests/adapters.py:94–95` — The PR scopes the optimization to verified connections (“If a verified connection is requested”). An HTTP URL gets the context even though `cert_verify()` sets `CERT_NONE`. For an HTTPS forwarding proxy, urllib3 2.8.1 applies that setting to the hostname-checking context, raising `ValueError`. Require an HTTPS origin before selecting the shared context.

**P2 · HTTPS proxy tunnels change trust stores** · `src/requests/adapters.py:304` — The PR asks us to check that “`verify=True` and `verify=False` still behave as expected”. For CONNECT over HTTPS, urllib3 2.8.1 creates a separate proxy context. Removing `conn.ca_certs` makes it load OS roots instead of Requests’ CA bundle, so proxy verification can change when the stores differ. Preserve the prior roots for proxy TLS when no explicit proxy policy is configured.

**Verification** — 11 focused offline tests passed. The sandbox blocked local socket creation for 16 other tests, so I checked the TLS paths against the Requests and urllib3 2.8.1 source.

**Summary** — Standards · 2 findings, most serious is missing regression tests. Spec · 6 findings, most serious is client identities crossing sessions.
