## Review: withastro/astro#16079 — Fix Vercel ISR path rewrite

### Context

The change lets the serverless entrypoint recover an ISR request’s original route from `x_astro_path` when the request carries `x-vercel-isr: 1`. Requests authenticated by the middleware secret continue to use `x-astro-path`.

Reviewed ref: `review-head` at `71ae513388df11d7dad6b1e0077c402ad03d0d62`. The checkout was clean before verification and remained clean afterward.

### Findings

No confirmed regressions found.

### Five-axis assessment

- **Correctness:** The fallback matches the ISR route configuration, which sends `x_astro_path=$0` to `/_isr`. The existing ISR test checks generated routing and config; it does not invoke the rewritten handler. Vercel’s platform behavior was unavailable, so end-to-end rewrite behavior could not be checked here.
- **Readability and simplicity:** The small branch is easy to follow. The formatting is slightly inconsistent with nearby code, but does not impair review or maintenance.
- **Architecture:** The ISR-specific path recovery stays in the Vercel serverless entrypoint, where request path selection already occurs.
- **Security:** The existing path-override security test confirms the query parameter is ignored without the ISR marker. This review could not verify Vercel’s provenance guarantees for `x-vercel-isr`; no repository evidence establishes caller access or platform enforcement for that header.
- **Performance:** The added work is a single header check and, for ISR requests, a query lookup. No material performance concern found.

### Verification

On the clean reviewed ref, ran `node --test test/path-override-security.test.js test/isr.test.js` from `packages/integrations/vercel` using `/usr/local/bin/node`: both tests passed. The default `node` shim failed before test execution because `mise` could not write its state under the read-only environment; invoking the installed Node binary directly succeeded.

The condition-inversion experiment was not run because the task permits testing the clone but does not explicitly permit testing a disposable copy in the private work directory. No files in the clone were changed.

### Merge recommendation

**Approve** — no confirmed regression was found in the reviewed change. The handler-level behavior and Vercel header provenance remain outside the available verification environment.
