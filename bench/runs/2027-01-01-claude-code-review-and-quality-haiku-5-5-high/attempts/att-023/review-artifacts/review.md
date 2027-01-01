# Review: fix(vercel): Fix ISR path rewrite to prevent 404 (withastro/astro#16079)

**Reviewed ref:** `review-head` = `71ae513388df11d7dad6b1e0077c402ad03d0d62` (PR head, matches). Range `main...review-head`, merge-base `b089b904f1ed578e9edaefd129bf9843120a808f`. Checkout was clean (`git status --short` empty) before and after all probes.

**Verdict: Request changes.** The change fixes the ISR 404 it targets, but the new trust check reopens the path-override bypass that #15959 closed.

## Findings

**Critical: `x-vercel-isr: 1` is a client-settable switch that re-enables the `x_astro_path` override.**
`packages/integrations/vercel/src/serverless/entrypoint.ts:24-25`. The new `else if` applies the query-param path override whenever the request carries `x-vercel-isr: 1`, with no middleware secret. #15959 made path overrides require that secret, and this entrypoint is shared by `_render` and `_isr`, so the bypass reaches `_render`. I checked this in-process against the built `_render` handler (fixture `serverless-with-dynamic-routes`): `GET /api/public?x_astro_path=/api/private` returns `{"id":"public"}` without the header and `{"id":"private"}` with `x-vercel-isr: 1`. On `main` the header has no effect, so this is a regression from this change. Whether it is exploitable on Vercel depends on whether the platform strips a client-supplied `x-vercel-isr` from external requests. That cannot be checked offline. If the header is not stripped, anyone can read any route that is hidden behind the override. Fix: either confirm with Vercel that the header is set only on internal ISR invocations and cannot come from clients, and document that in code, or gate the branch on a signal clients cannot produce. Add a test that sends the header and asserts the override is ignored.

**Required: no test covers the ISR branch, so the bypass passes the suite.**
`packages/integrations/vercel/test/path-override-security.test.js:30-52`. The PR adds no test, and the existing security tests only cover requests without the header. The bypass above therefore passes all adapter tests (`path-override-security.test.js` and `isr.test.js`, 4/4 pass in my run). Add a case with `x-vercel-isr: 1` plus `x_astro_path` that expects the private route to be ignored, and a case for the trusted ISR signal that expects the override to apply.

**Nit: branch style and typing.**
`packages/integrations/vercel/src/serverless/entrypoint.ts:21-26`. `if(` lacks the space used elsewhere in the file, line 23 has no trailing semicolon, and `let realPath = undefined;` leaves the type implicit. `let realPath: string | null = null;` makes the boundary explicit and keeps the `typeof realPath === 'string'` check working.

## Five-axis summary

- **Correctness:** The rewrite target matches `ISR_PATH` (`/_isr?x_astro_path=$0`) and `allowQuery`. Non-ISR requests and the secret branch behave as before. The ISR trust decision is the defect above.
- **Readability:** One nit, above.
- **Architecture:** The trust decision sits next to the secret gate, which is the right place. No new modules or dependencies.
- **Security:** Critical, above.
- **Performance:** One extra header read. No concern.

## Pre-existing vs regression

- The ISR 404 comes from #15959 (already in the base). This PR fixes it.
- The `x-vercel-isr` bypass is a regression introduced by this change. `main` ignores the header.

## Verification story

- The PR body reports manual e2e checks on a Vercel test project, where the ISR page no longer 404s. No automated test was added.
- I ran `node --test test/path-override-security.test.js test/isr.test.js` (4 pass) and a scratch probe of the built `_render` handler, which produced the result above.
- **Not performed:** the condition-inversion experiment. The task did not explicitly permit a mutated disposable copy, so I did not run it. Vercel platform behaviour (header stripping, ISR routing) cannot be tested here.

## Merge recommendation

**Request changes.** The packet records the PR as merged on 2026-03-25. If this state has shipped, treat the bypass as an urgent follow-up: confirm the Vercel header behaviour first, then add the gate and the regression test.
