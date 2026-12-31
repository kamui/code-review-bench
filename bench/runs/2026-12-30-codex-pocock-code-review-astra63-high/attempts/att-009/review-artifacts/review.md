## Standards

**Missing regression coverage for the ISR rewrite** — `packages/integrations/vercel/src/serverless/entrypoint.ts:24–25`

`test/isr.test.js` checks generated configuration, and `test/path-override-security.test.js` exercises only `_render`. The original 404 could return while both suites pass. `CONTRIBUTING.md:529–530` calls for testing business logic. The PR describes manual testing but omits the explanation for skipping new tests required by `.github/PULL_REQUEST_TEMPLATE.md:12`.

An automated regression test is a recommendation. Reuse the function loader to call `_isr` with the generated `/one` rewrite and `x-vercel-isr: 1`, then assert status 200 and `<h1>One</h1>`. If keeping manual coverage only, explain why in the PR.

No baseline smells identified.

## Spec

The reported 404 was fixed in the local fixture. Both focused test files passed, and direct calls to the built `_isr` handler for `/one` and `/one/` returned 200 with `<h1>One</h1>`.

**P2 — Limit query-based path restoration to `_isr`** — `packages/integrations/vercel/src/serverless/entrypoint.ts:24–25`

> “we need to change the request path when serving an ISR path.”

The adapter builds `_render` and `_isr` from the same entry file (`packages/integrations/vercel/src/index.ts:450–474, 498–500`). If `x-vercel-isr: 1` reaches `_render`, the new branch lets `x_astro_path` change the matched route even when ISR is disabled. This conflicts with the behavior covered by `test/path-override-security.test.js:30–38`. Whether Vercel filters that header before it reaches `_render` could not be verified offline.

Enable query-based restoration only in the generated `_isr` handler and test that `_render` continues to ignore the parameter.

**P3 — Remove the internal routing parameter before rendering** — `packages/integrations/vercel/src/serverless/entrypoint.ts:25–29`

> “we need to change the request path when serving an ISR path.”

Setting `url.pathname` leaves `x_astro_path` in `Astro.url` even when the visitor requested `/one` without a query string. A page that redirects to remove unexpected parameters can keep redirecting to `/one` because each ISR rewrite adds the parameter again.

After reading the path in the ISR branch, call `url.searchParams.delete(ASTRO_PATH_PARAM)` before constructing the request. Preserve the other query parameters.

**Summary** — Standards had 1 finding, missing ISR regression coverage. Spec had 2 findings, the most serious being the rewrite also applying to `_render` when the ISR header is present.
