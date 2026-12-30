## Review: Fix ISR path rewrite to prevent 404 (#16079)

### Context

The merge-base already had the ISR 404. Vercel routes `/one` to `/_isr?x_astro_path=/one`, but the handler previously restored paths only for authenticated middleware. The new fallback restored `/one` in the built fixture.

### Findings

**packages/integrations/vercel/src/serverless/entrypoint.ts:24–25** — Verify the source of the ISR marker. The same handler serves `_render` even when ISR is disabled (`src/index.ts` lines 451–474 and 502–505). With `x-vercel-isr: 1`, it now lets `x_astro_path` select the route before `app.match` without a valid middleware secret. If Vercel forwards that header from clients, Astro can serve a different route from the one checked upstream. Document the platform guarantee that Vercel strips or overwrites this header on ordinary requests, or bind the override to trusted metadata generated for `_isr` and keep `_render` on its existing path.

**packages/integrations/vercel/src/serverless/entrypoint.ts:24–25** — Add a runtime regression test for the ISR 404. `test/isr.test.js` checks generated configuration only, and the existing `_render` tests omit the ISR marker. Both suites can pass while the handler still returns 404 for `/one`. Load the built `_isr` function in `test/isr.test.js`, fetch `/_isr?x_astro_path=/one` with `x-vercel-isr: 1`, and assert HTTP 200 and `<h1>One</h1>`. Keep a negative control for ordinary requests.

### Five-axis assessment

- **Correctness** — The fixture rendered the expected page. Authenticated middleware retains precedence, and a missing parameter leaves the path intact. Runtime coverage is missing.
- **Readability** — The branch order is clear. The code gives no rationale for trusting the ISR header.
- **Architecture** — The rewrite belongs in the adapter. Sharing the entrypoint makes the new condition apply to both functions.
- **Security** — Locals still require the middleware secret. Client control of the ISR marker on Vercel remains unverified.
- **Performance** — The fallback adds a header check and a conditional query lookup. The changeset declares a patch release with no dependency changes.

### Verification

Verified a clean `review-head` at `71ae513388df11d7dad6b1e0077c402ad03d0d62` before testing against merge-base `b089b904f1ed578e9edaefd129bf9843120a808f`. Both focused test files passed and their fixture builds succeeded. Calling the built ISR handler in-process returned HTTP 200 with `<h1>One</h1>`.

The author’s deployment comparison included other changes. Offline verification excluded Vercel’s edge and cache. The execution policy did not authorize testing a disposable copy, so I skipped condition inversion.

### Verdict

**Request changes** — Establish the ISR header’s trust boundary and add the handler regression test before merging.
