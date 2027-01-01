packages/integrations/vercel/src/serverless/entrypoint.ts:L24-25: 🔴 bug: `x-vercel-isr: 1` header trusted without middleware secret. Any client can send it and pick the rendered path via `?x_astro_path=`. Fix: honor this branch only in the ISR function.

Security detail: the new `else if` runs when `hasValidMiddlewareSecret` is false, so it is the only path override that needs no secret. Reproduced locally against the built `_render` function: `GET /api/public?x_astro_path=/api/private` with header `x-vercel-isr: 1` returns the `/api/private` page (`{"id":"private"}`); without the header it returns `public`. The existing security tests only cover the no-header case, so they pass. Whether Vercel strips a client-supplied `x-vercel-isr` was not verifiable here (platform unavailable). If it does not, any route can be rendered by URL on any function using this entrypoint, while edge middleware evaluated only the original URL. Fix: pass a build-time flag from `buildISRFolder` so only the `_isr` entry reads `x_astro_path` from the query; `_render` keeps the secret-only check.

packages/integrations/vercel/src/serverless/entrypoint.ts:L24: ❓ q: does Vercel set `x-vercel-isr: 1` on ISR revalidation requests and overwrite any client-supplied value? Answer decides severity of the L24-25 finding.

packages/integrations/vercel/src/serverless/entrypoint.ts:L24: 🟡 risk: no test covers the new ISR branch; `test/path-override-security.test.js` only tests the no-header case. Add test: `_isr` honors `x_astro_path` with `x-vercel-isr: 1`; `_render` ignores it.

packages/integrations/vercel/src/serverless/entrypoint.ts:L22-23: 🔵 nit: missing space after `if` and missing `;` on `realPath = request.headers.get(ASTRO_PATH_HEADER)`. Use `if (` and add `;`.

packages/integrations/vercel/src/serverless/entrypoint.ts:L21: 🔵 nit: `let realPath = undefined;` reads oddly next to `typeof realPath === 'string'`. Use `let realPath: string | null = null;`.
