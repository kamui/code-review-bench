## Review: Fix ISR path rewrite to prevent 404 (#16079)

### Context

The fix restores the original path for marked ISR requests. I verified that `git status --short` was empty before and after testing and that `review-head` was at `71ae513388df11d7dad6b1e0077c402ad03d0d62`. I reviewed `main...review-head` from merge-base `b089b904f1ed578e9edaefd129bf9843120a808f`.

### Findings

**Restrict path restoration to the ISR function** — `packages/integrations/vercel/src/serverless/entrypoint.ts:24–25`

The new branch lets `x-vercel-isr: 1` and `x_astro_path` change the route before `app.match()` without a valid middleware secret. `src/index.ts:450–474, 499, 702–703` packages this same handler for `_render`, even with ISR disabled. At the merge-base, `_render` ignored query overrides. If the marker reaches `_render`, Astro can now serve a different route from the one checked upstream. Whether Vercel strips client-supplied markers is unverified. Use a dedicated `_isr` wrapper or a trusted per-function flag to enable the rewrite only there. Keep `_render` overrides behind the middleware secret.

**Cover the original 404 in the built handler** — `packages/integrations/vercel/test/isr.test.js:28–74`

The ISR tests check generated configuration only. `test/path-override-security.test.js:30–52` exercises `_render` without the ISR marker. Neither suite checks that Astro actually renders the requested ISR page. Reuse the function loader from `path-override-security.test.js` to call `_isr` at `/_isr?x_astro_path=/one` with the marker and assert HTTP 200 and `<h1>One</h1>`. Also cover `_render` retaining its original route when both inputs are present.

**Optional:** Preserve streamed bodies during the rewrite — `packages/integrations/vercel/src/serverless/entrypoint.ts:24–33`

A marked POST with a body to the built `_isr` fixture threw `RequestInit: duplex option is required when sending a body` before route matching on Node 24. The constructor predates this PR, but the new branch sends ISR requests through it. Generated routes have no method filter, and I could not verify whether Vercel marks body-bearing requests. If these requests are supported, pass `duplex: 'half'` when forwarding the body, as in `packages/astro/src/core/routing/rewrite.ts:164–168`. Otherwise restrict the rewrite to supported methods.

### Five-axis assessment

- **Correctness** — The built handler rendered `/one` for a marked GET. The missing runtime coverage and body handling are detailed above.
- **Readability** — The branch order makes the existing middleware header take precedence.
- **Architecture** — The adapter owns path restoration, but the shared entrypoint lacks a reliable distinction between functions.
- **Security** — The locals check still requires the secret. It does not protect route selection when the locals header is absent.
- **Performance** — The added header and query lookups introduce no extra I/O or dependencies.

### Verification

Both focused fixtures built and all four tests in `isr.test.js` and `path-override-security.test.js` passed. In process, the same GET to the generated ISR destination returned 200 with the expected heading when marked and 404 without the marker.

The separate edge middleware suite failed offline. Routing its fetch to the local `_render` handler produced a duplicate cookie in the cookie assertion. That request used the unchanged authenticated branch, so I found no link to the ISR change.

The author's manual deployment included other changes. Vercel's edge, firewall and cache were unavailable for independent verification. I skipped condition inversion because the checkout was read-only and testing a modified disposable copy was not authorized.

### Verdict

**Request changes** — Scope the override to ISR and add runtime coverage for both handlers before merging.
