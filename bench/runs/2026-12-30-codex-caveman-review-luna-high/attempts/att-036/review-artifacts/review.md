L95: 🔴 bug: `cert=` loads each client chain into this shared context, so concurrent requests with different client certificates can use the wrong identity. Use an isolated preloaded context per client certificate.
L76: 🟡 risk: loading the bundle at import makes a missing or unextractable CA file prevent even HTTP and `verify=False` use. Defer this load until verified HTTPS is requested.
