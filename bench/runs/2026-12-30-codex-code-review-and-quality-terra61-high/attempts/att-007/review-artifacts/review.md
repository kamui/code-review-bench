## Review: fix(vercel): Fix ISR path rewrite to prevent 404

### Findings

1. **packages/integrations/vercel/src/serverless/entrypoint.ts:24–25** — Required: Can this path override be restricted to authenticated ISR requests? The same entrypoint is used by `_render`, and this branch accepts `x_astro_path` based solely on `x-vercel-isr: 1`. If Vercel forwards a client-supplied `x-vercel-isr` header, a request routed to `_render` can select a different Astro route, potentially bypassing Vercel path-based routing or edge middleware. The repository does not establish that the platform strips or overwrites that header, and platform behavior was unavailable for this review. Please establish that guarantee or authenticate and restrict the override, and add a test for the untrusted-header case.

2. **packages/integrations/vercel/src/serverless/entrypoint.ts:24–25** — Required: Add a handler-level regression test for ISR path restoration. The existing ISR tests assert generated configuration, but never invoke the new branch, so they can pass even if the original 404 returns. Exercise a request to the built ISR handler with the ISR marker and `x_astro_path`, and assert that the intended page is rendered.

### Five-axis assessment

- **Correctness:** The change restores the path from the ISR query parameter, but the new behavior lacks a handler-level regression test.
- **Readability:** The small branch is understandable; its trust assumption needs to be explicit and supported.
- **Architecture:** The entrypoint is shared by the ISR and normal serverless functions, making the scope of the override significant.
- **Security:** The new header-based trust boundary needs the platform guarantee or an authenticated restriction described above.
- **Performance:** No material performance issue identified in this change.

### Verification

The checkout was clean and `HEAD` was `71ae513388df11d7dad6b1e0077c402ad03d0d62` (`review-head`); the merge-base was `b089b904f1ed578e9edaefd129bf9843120a808f`. The focused `isr.test.js` and `path-override-security.test.js` files passed using Node. Their fixture builds ran as part of those tests; a full monorepo build was not run. The author reported manual Vercel testing, but the Vercel platform was unavailable for independent verification.

The condition inversion experiment was not performed: the task does not explicitly permit testing a disposable copy in the private work directory, and the checkout must not be modified. No pre-existing issue is reported as a regression.

### Verdict

**Request changes.** Resolve the ISR trust boundary and add a regression test before merging.
