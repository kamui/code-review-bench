## Standards

**Low — Add a regression test for the ISR rewrite or explain its omission.** [`packages/integrations/vercel/src/serverless/entrypoint.ts:24–25`](packages/integrations/vercel/src/serverless/entrypoint.ts#L24-L25)

[The PR template](.github/PULL_REQUEST_TEMPLATE.md#L12) asks contributors to explain why they omitted tests. The PR describes a manual check on a deployment containing other changes but gives no reason for skipping a regression test. `test/isr.test.js` checks generated configuration only, so the 404 could recur while that suite stays green.

Use the function loader from `test/path-override-security.test.js` to call the built `_isr` handler for `/one` and assert HTTP 200 with `<h1>One</h1>`, or explain the omission in the PR.

No baseline smells found.

## Spec

**Medium — The ISR rewrite also applies to `_render`.** [`packages/integrations/vercel/src/serverless/entrypoint.ts:24–25`](packages/integrations/vercel/src/serverless/entrypoint.ts#L24-L25)

The PR says “we need to change the request path when serving an ISR path.” [The adapter](packages/integrations/vercel/src/index.ts#L450-L499) packages the same entrypoint for `_isr` and `_render`, and uses it when ISR is disabled. If `_render` receives `x-vercel-isr: 1`, the new branch lets `x_astro_path` replace the requested route without a valid middleware secret. That conflicts with the behavior covered by [the existing `_render` test](packages/integrations/vercel/test/path-override-security.test.js#L30-L38). Whether Vercel filters that header on ordinary requests remains unverified.

Restrict the query override to an `_isr`-specific wrapper or a flag set when building that function. Test that `_isr` restores the route and `_render` ignores the override even when the marker is present.

Both focused test files passed. In a separate in-process check, the built `_isr` handler returned HTTP 200 and `<h1>One</h1>` for `/_isr?x_astro_path=/one` with `x-vercel-isr: 1`.

**Summary** — Standards has 1 finding (low, unexplained test omission). Spec has 1 finding (medium, ISR rewrite also applies to `_render`).
