## Review: fix(vercel): Fix ISR path rewrite to prevent 404

### Context

The patch restores the original page path before Astro matches an ISR request. The 404 predates this PR. The new path override on ordinary render requests is a regression at the handler boundary.

### Findings

**packages/integrations/vercel/src/serverless/entrypoint.ts:24–25** — Both `_render` and `_isr` use the same entrypoint (`src/index.ts:453,474,703`). If a client’s `x-vercel-isr: 1` reaches `_render`, `x_astro_path` now selects the route before `app.match` without a valid middleware secret. This also applies to deployments with ISR disabled. Platform header filtering was unavailable to verify offline. Gate the fallback on a build-time flag specific to the generated `_isr` function. Extend the `_render` public/private test in `path-override-security.test.js` with the ISR header and assert that the public route still handles the request.

**packages/integrations/vercel/src/serverless/entrypoint.ts:25** — The original 404 still lacks a regression test. `test/isr.test.js` checks generated configuration only, so it never exercises path restoration. Load the built `_isr` handler using the function loader pattern in `path-override-security.test.js`. Fetch `/_isr?x_astro_path=/one` with `x-vercel-isr: 1` and assert both HTTP 200 and `<h1>One</h1>`.

### Five-axis assessment

- **Correctness** — The built ISR handler rendered the expected page for the marked request. Automated coverage misses that behavior.
- **Readability & simplicity** — The branch makes middleware precedence clear.
- **Architecture** — The adapter owns the rewrite and reuses `ASTRO_PATH_PARAM`. The shared entrypoint needs a way to distinguish the two functions.
- **Security** — The middleware secret still protects locals. The new path override relies on an external header even on ordinary render requests.
- **Performance** — The extra header lookup and conditional query parsing add little work per request.

### Verification

I verified a clean `review-head` at `71ae513388df11d7dad6b1e0077c402ad03d0d62` before testing and reviewed `main...review-head` from merge-base `b089b904f1ed578e9edaefd129bf9843120a808f`. The working tree stayed clean. Both focused test files passed under Node 24 and built their fixtures successfully. Calling the built ISR handler in process returned 200 with the One page when marked and 404 without the header.

The author reported a before-and-after deployment check with additional changes in the fixed deployment. Live Vercel routing, header filtering and caching were unavailable offline. I used the supplied adapter build. The execution policy did not authorize condition inversion on a disposable copy, so I skipped that experiment.

### Verdict

**Request changes** — Scope the query override to the ISR function and cover both handlers with regression tests.
