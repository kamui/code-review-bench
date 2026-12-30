## Review: fix(vercel): Fix ISR path rewrite to prevent 404 (#16079)

### Context

The patch restores the original pathname before Astro matches an ISR request. The built fixture served the intended page, but the new branch also changes routing in the ordinary serverless handler.

### Findings

**Restrict path restoration to the generated `_isr` function.** `packages/integrations/vercel/src/serverless/entrypoint.ts:24–25`

`_render` and `_isr` share an entry file. The adapter also uses it when ISR is disabled (`src/index.ts:450–453, 474, 498–499, 702–703`). On `main`, only authenticated middleware could change the matched path. Now any request reaching `_render` with `x-vercel-isr: 1` can select the route through `x_astro_path` before `app.match()`. The locals check only guards `x-astro-locals`. Whether Vercel strips client-supplied markers is unverified. Move the query rewrite into an ISR-only wrapper or use a trusted per-function flag. Keep `_render` path overrides behind the middleware secret.

**Add a runtime regression test for the 404 fix.** `packages/integrations/vercel/test/isr.test.js:16–74`

The ISR tests inspect generated JSON, so they never exercise the new branch. The existing `_render` tests check the query and path header separately and omit the ISR marker. Reuse the function loader from `test/path-override-security.test.js:5–15`. Fetch the generated `/one` destination with the ISR marker and assert 200 and `<h1>One</h1>`. Also assert that `_render` keeps its original route when both the marker and path parameter are present.

**Consider:** **Preserve request bodies during path restoration.** `packages/integrations/vercel/src/serverless/entrypoint.ts:24–33`

A form POST to the built `_isr` handler with the ISR marker threw `RequestInit: duplex option is required when sending a body` before matching. The constructor predates this PR, but the new branch exposes it to ISR requests. I could not verify whether Vercel forwards marked POSTs. If supported, pass `duplex: 'half'` for streamed bodies as in `packages/astro/src/core/routing/rewrite.ts:166–168`. Otherwise, limit restoration to supported methods.

**Optional:** **Remove the internal routing parameter after consuming it.** `packages/integrations/vercel/src/serverless/entrypoint.ts:25–29`

Changing only `url.pathname` leaves `x_astro_path` visible to the restored page. Astro also copies `url.search` into trailing-slash redirects (`packages/astro/src/core/app/base.ts:389–405`). Delete `ASTRO_PATH_PARAM` only in the ISR branch and preserve unrelated query parameters.

### Five-axis assessment

- **Correctness** — The marked GET works. Runtime coverage is missing, and the body-handling limitation is described above.
- **Readability and simplicity** — Middleware precedence is clear. The patch changeset matches the scope.
- **Architecture** — The shared entrypoint lacks a trusted way to distinguish the two functions.
- **Security** — The new route override depends on header provenance. The middleware secret still protects locals.
- **Performance** — The rewrite adds bounded work per request with no new I/O or dependencies.

### Verification

- Reviewed `main...review-head` from merge-base `b089b904f1ed578e9edaefd129bf9843120a808f`. Verified clean `review-head` at `71ae513388df11d7dad6b1e0077c402ad03d0d62` before and after testing. `git diff --check` passed.
- Both fixtures built and all four tests passed under Node 24.24.0 with `node --test --test-isolation=none --test-reporter=tap test/path-override-security.test.js test/isr.test.js`. I used the supplied adapter build.
- In process, marked ISR requests for `/one` and `/one/` returned 200 with the One heading. The same `/one` destination without the marker returned 404. Excluded `/two` returned 200 through `_render`.
- The author’s manual deployment included other changes. Vercel’s edge and cache behavior were unavailable offline. I skipped condition inversion because the checkout was read-only and testing a modified disposable copy was not authorized.

### Verdict

**Request changes** — Isolate the ISR override from `_render` and add runtime tests for both functions before merging.
