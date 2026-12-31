## Review: #16079 — fix(vercel): Fix ISR path rewrite to prevent 404

### Context

The fix restores the original pathname before Astro matches an ISR request. The built handler served `/one` successfully, but the new path override also runs in ordinary serverless functions.

### Findings

`packages/integrations/vercel/src/serverless/entrypoint.ts:24–25` **Keep the query rewrite out of `_render`.** Both functions use the same entry file (`src/index.ts:450–474, 498–499, 702–703`). I confirmed that even the non-ISR fixture’s `_render` bundle contains this branch. On `main`, a request without the middleware secret could not change the matched path. Now, if `x-vercel-isr: 1` reaches `_render`, `x_astro_path` selects the route before `app.match`. Vercel’s filtering of incoming headers could not be verified offline. Move path restoration into an ISR-only wrapper or gate it with trusted function-specific configuration. Add a `_render` regression test that preserves the original route when both the marker and query parameter are present.

**Consider:** `packages/integrations/vercel/src/serverless/entrypoint.ts:24–33` **Preserve request bodies during ISR rewrites.** A form POST to the built `_isr` handler for `/one` with the ISR marker threw `TypeError: RequestInit: duplex option is required when sending a body` on Node 24. The constructor predates this PR, but the new branch now sends marked requests with bodies through it. The generated routes have no method restriction. Whether Vercel marks POST requests is unverified. When forwarding `request.body`, set `duplex: 'half'` as Astro does in `packages/astro/src/core/routing/rewrite.ts:168`, and cover a body-bearing request.

`packages/integrations/vercel/test/isr.test.js:16–74` **Test the rendered ISR page.** The existing tests assert the prerender configuration and route table. Both were already correct when `/one` returned 404. The PR adds no test that executes the new branch. Reuse the function loader from `test/path-override-security.test.js` to call `_isr` with `/_isr?x_astro_path=/one` and `x-vercel-isr: 1`. Assert status 200 and `<h1>One</h1>` so a fallback page cannot pass.

### Five-axis assessment

- **Correctness** — The marked GET renders the expected page. The body-handling limitation and missing runtime coverage are detailed above.
- **Readability** — The branch order makes authenticated middleware precedence clear.
- **Architecture** — The adapter reuses `ASTRO_PATH_PARAM`. The shared entrypoint lacks a distinction between the two generated functions.
- **Security** — Locals still require the middleware secret. The new path override depends on a request header whose provenance the handler cannot establish.
- **Performance** — The change adds a header lookup and conditional query parsing. No new I/O, dependencies, or repeated rendering.

### Verification

- Verified clean `review-head` at `71ae513388df11d7dad6b1e0077c402ad03d0d62` before and after testing. Reviewed `main...review-head` from merge-base `b089b904f1ed578e9edaefd129bf9843120a808f`. `git diff --check` passed.
- Both fixture builds and all four tests in `isr.test.js` and `path-override-security.test.js` passed. In-process, the same ISR GET returned 200 with the expected heading when marked and 404 without the marker.
- The separate edge middleware suite failed offline. With its fetch routed to the fixture’s local `_render`, the cookie assertion received `foo=bar` twice. That authenticated middleware path skips the new branch, so I did not attribute the failure to this PR.
- The author’s manual deployment included other changes. Vercel’s edge, firewall, and cache were unavailable. I used the supplied adapter build and skipped condition inversion because testing a disposable copy was not authorized.

### Verdict

**Request changes** — Isolate the ISR override from `_render` and add runtime regression coverage before merging.
