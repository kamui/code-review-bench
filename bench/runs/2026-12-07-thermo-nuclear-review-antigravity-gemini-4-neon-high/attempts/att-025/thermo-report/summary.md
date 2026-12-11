# Thermo Nuclear Review — `withastro/astro#16079`

**Reviewed range:** `b089b904f1ed578e9edaefd129bf9843120a808f..71ae513388df11d7dad6b1e0077c402ad03d0d62` (`main...review-head`)  
**Changed files:**
- `packages/integrations/vercel/src/serverless/entrypoint.ts` (+7 / −1)
- `.changeset/common-cats-travel.md` (+5 / −0)

## Summary

This PR attempts to restore Vercel ISR path rewriting after PR #15959 (`335a20416`, "Require trusted secret for path overrides") broke ISR by removing `ASTRO_PATH_PARAM` (`x_astro_path`). However, gating `url.searchParams.get(ASTRO_PATH_PARAM)` solely on `request.headers.get('x-vercel-isr') === '1'` in the shared serverless entrypoint re-introduces the untrusted path-override vulnerability across two distinct attack paths:

1. **On `_render` (all SSR deployments, including `isr: false`)**, trusting a static, undocumented `x-vercel-isr: 1` header without a build-time secret or config/path check allows header-spoofed `x_astro_path` path overrides whenever `x-vercel-isr` is not stripped before reaching the handler.
2. **On `_isr` (all deployments with `isr` enabled)**, even if Vercel's platform strips client-supplied `x-vercel-isr` headers on every external request, directly requesting `/_isr?x_astro_path=<target>` causes Vercel itself to invoke `_isr.func` with a genuine `x-vercel-isr: 1` header and the attacker's arbitrary `x_astro_path` value, bypassing `isr.exclude`, Vercel Edge Middleware (`middlewareMode: 'edge'`), and path-based access controls, and enabling unauthorized ISR caching of excluded routes.

No issues were found in `.changeset/common-cats-travel.md`.

---

## Findings

### Finding 1: Static, undocumented `x-vercel-isr: 1` header check re-opens untrusted `x_astro_path` path overrides on `_render` (including non-ISR deployments)

- **Priority:** High
- **File and lines:** `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 21–26 (affecting lines 27–36 and 58–62)
- **Evidence traced:**
  - PR #15959 (`335a20416`) fixed untrusted path overrides by removing `ASTRO_PATH_PARAM` (`x_astro_path`) and restricting `realPath` overrides to requests carrying the per-build random `middlewareSecret` (`crypto.randomUUID()` at `packages/integrations/vercel/src/index.ts:261`, checked at `entrypoint.ts:19–20`).
  - This PR adds an `else if` branch at `entrypoint.ts:24–26` that reads `realPath = url.searchParams.get(ASTRO_PATH_PARAM)` whenever `request.headers.get('x-vercel-isr') === '1'`, and then rewrites `url.pathname = realPath` (line 28) before `app.match(request)` (line 36) and `app.render(request, ...)` (lines 58–62).
  - `packages/integrations/vercel/src/index.ts:450–508` and `702–703` build both `_render.func` (for every SSR deployment, even when `isr: false`) and `_isr.func` (when `isr` is enabled) from this exact same `entrypoint.ts`.
  - The new branch requires no cryptographic/build-time secret, does not check whether `isr` is even enabled in `virtual:astro-vercel:config` (which only exports `middlewareSecret` and `skewProtection`), and does not verify `url.pathname === '/_isr'`. `x-vercel-isr` is never set or stripped anywhere in `@astrojs/vercel` and is not a documented client-stripped Vercel security boundary header for non-ISR serverless routes.
  - Existing security tests in `packages/integrations/vercel/test/path-override-security.test.js` only test `x_astro_path` without `x-vercel-isr: 1`, so they do not catch this regression.
  - **Verified in-process** against the built `_render` handler of `packages/integrations/vercel/test/fixtures/serverless-with-dynamic-routes` (a non-ISR deployment, the same fixture used by `test/path-override-security.test.js`):
    - `new Request('https://example.com/api/public?x_astro_path=/api/private')` -> `200 {"id":"public"}`
    - `new Request('https://example.com/api/public?x_astro_path=/api/private', { headers: { 'x-vercel-isr': '1' } })` -> `200 {"id":"private"}`
  - **Verified in-process** on `packages/integrations/vercel/test/fixtures/isr`'s `_render` handler:
    - `new Request('https://example.com/two?x_astro_path=/api/secret', { headers: { 'x-vercel-isr': '1' } })` -> `200 OK secret`
  - Additionally, when a non-GET request carrying a body (such as `POST`) hits this branch with `x-vercel-isr: 1` and `x_astro_path`, lines 29–33 construct `new Request(url.toString(), { method: request.method, headers: request.headers, body: request.body })` without `duplex: 'half'`, throwing an unhandled `TypeError: RequestInit: duplex option is required when sending a body.` (verified in-process).
- **Vulnerability / impact:**
  - Directly re-introduces the untrusted path-override vulnerability fixed in PR #15959 on every SSR Vercel deployment (even when `isr` is disabled). Anywhere `x-vercel-isr` is not stripped before reaching `_render` (e.g., on non-ISR routes if Vercel does not strip this undocumented header for `_render`, in non-Vercel / self-hosted Build Output API runtimes, or on direct `_render` invocations), an external attacker can supply `x-vercel-isr: 1` and `?x_astro_path=/protected` to rewrite `url.pathname` to any SSR route in the application—bypassing path-based access controls (Vercel Firewall/WAF rules, `vercel.json` redirects/headers, and Vercel Edge Middleware via direct `/_render` calls) and crashing `POST` handlers with unhandled `TypeError`s.

### Finding 2: Unauthenticated `x_astro_path` on `_isr` allows bypassing `isr.exclude`, Vercel Edge Middleware, and path-based access controls even without header spoofing

- **Priority:** High
- **File and lines:** `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24–26 (in interaction with `packages/integrations/vercel/src/index.ts:63`, `451–516`, `597`, `702–715`)
- **Evidence traced:**
  - Even assuming Vercel's platform strips client-supplied `x-vercel-isr` headers on every external request and only injects `x-vercel-isr: 1` on genuine `_isr` invocations, trusting `url.searchParams.get(ASTRO_PATH_PARAM)` without authenticating the rewrite or validating that the target route is ISR-eligible remains unconditionally exploitable on every deployment with `isr` enabled.
  - `packages/integrations/vercel/src/index.ts:597` normalizes routes via `normalizeRoutes`, which places `{ "handle": "filesystem" }` first in `.vercel/output/config.json` (verified in `test/fixtures/isr/.vercel/output/config.json:4–6`), before all `isr.exclude` rules and `_middleware` routes. This makes `.vercel/output/functions/_isr.func` directly addressable at `/_isr`.
  - `packages/integrations/vercel/src/index.ts:702–715` writes `"allowQuery": ["x_astro_path"]` and `"passQuery": true` into `_isr.prerender-config.json` (verified in `test/isr.test.js:20–25`).
  - Consequently, an unauthenticated client sending `GET /_isr?x_astro_path=<any-route>` (with no spoofed headers) matches `{ "handle": "filesystem" }` -> `_isr.func` directly: Vercel itself invokes `_isr` as a legitimate ISR request (setting `x-vercel-isr: 1`) while forwarding the attacker's arbitrary `x_astro_path` query parameter.
  - At `entrypoint.ts:24–36`, `realPath` is read directly from `url.searchParams.get(ASTRO_PATH_PARAM)` and assigned to `url.pathname` with no validation that the request came from a legitimate ISR rewrite rule or that the target path is not excluded from ISR (such as `isr.exclude` routes, `/_image`, or `/_server-islands`, which `index.ts:454–496` explicitly routes to `_middleware` or `_render`).
  - Likewise, if a request to a legitimate ISR route with a client-supplied `x_astro_path` (e.g. `GET /one?x_astro_path=/api/secret`) reaches `_isr` with the client parameter ordered before the rewrite's `$0` parameter (`/_isr?x_astro_path=/api/secret&x_astro_path=/one`), `url.searchParams.get(ASTRO_PATH_PARAM)` returns the first (attacker-controlled) value.
  - **Verified in-process** against the built `_isr` handler of `packages/integrations/vercel/test/fixtures/isr` (where `/two`, `/excluded/*`, and `/api/*` are explicitly listed in `isr.exclude` in `test/fixtures/isr/astro.config.mjs:10`):
    - `new Request('https://example.com/_isr?x_astro_path=/two', { headers: { 'x-vercel-isr': '1' } })` -> `200` rendering `<h1>Two</h1>`
    - `new Request('https://example.com/_isr?x_astro_path=/api/secret', { headers: { 'x-vercel-isr': '1' } })` -> `200 OK secret`
    - `new Request('https://example.com/_isr?x_astro_path=/api/secret&x_astro_path=/one', { headers: { 'x-vercel-isr': '1' } })` -> `200 OK secret`
- **Vulnerability / impact:**
  - **Vercel Edge Middleware (`middlewareMode: 'edge'`) bypass:** When `isr` is combined with `middlewareMode: 'edge'`, `packages/integrations/vercel/src/index.ts:465` routes `isr.exclude` paths to `_middleware` so authentication/authorization middleware runs before `_render`. Requesting `/_isr?x_astro_path=/excluded-route` directly hits `{ "handle": "filesystem" }` -> `_isr.func` and completely skips `_middleware`. Because `entrypoint.ts:40–46` only returns `403` when `x-astro-locals` is present without the secret, the excluded route renders directly with `locals = {}`.
  - **`isr.exclude` bypass and unauthorized ISR caching / web cache deception:** Dynamic or private routes explicitly excluded from ISR (as well as `/_image` and `/_server-islands`, which `index.ts:488` routes to `_render`) can be executed inside `_isr.func` and cached in Vercel's shared ISR CDN cache under `/_isr?x_astro_path=<path>` for `expiration` seconds (or indefinitely when `expiration: false`).
  - **Path-based WAF / Vercel Firewall / routing bypass:** Access-control or routing rules scoped to `/admin` or `/api/*` evaluate the external path `/_isr`, while `entrypoint.ts` internally rewrites `url.pathname` to the protected route and renders it.
