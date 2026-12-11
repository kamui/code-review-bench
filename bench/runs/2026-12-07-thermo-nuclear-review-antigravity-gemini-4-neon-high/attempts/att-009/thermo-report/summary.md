# Thermo Nuclear Review — `withastro/astro#16079`

**Reviewed range:** `b089b904f1ed578e9edaefd129bf9843120a808f..71ae513388df11d7dad6b1e0077c402ad03d0d62` (`main...review-head`)  
**Changed files:** `.changeset/common-cats-travel.md`, `packages/integrations/vercel/src/serverless/entrypoint.ts`

## Summary

This PR attempts to fix an ISR 404 regression introduced by PR #15959 (`335a20416`, "Require trusted secret for path overrides") by restoring `x_astro_path` query-parameter pathname rewriting whenever `request.headers.get('x-vercel-isr') === '1'`.

That approach introduces two High-priority security vulnerabilities in `packages/integrations/vercel/src/serverless/entrypoint.ts`:

1. **On `_render` (all Vercel SSR deployments, even when `isr: false`):** trusting a static, unauthenticated `x-vercel-isr: 1` header in the shared entrypoint reopens the exact arbitrary path-override vulnerability fixed in PR #15959.
2. **On `_isr` (ISR-enabled deployments, even if Vercel's edge strips client-supplied `x-vercel-isr`):** trusting an unvalidated `x_astro_path` query parameter on the publicly addressable `/_isr` function allows any external client to invoke routes explicitly excluded from ISR (`isr.exclude`, `/_image`, `/_server-islands`) and routes protected by Vercel Edge Middleware (`_middleware`) or path-based WAF rules, while caching excluded responses in Vercel's ISR cache.

---

## Findings

### Finding 1: Unauthenticated `x-vercel-isr: 1` header check reintroduces arbitrary path override on `_render` (bypasses PR #15959)

- **Priority:** High
- **File:** `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 21–26 (override applied at lines 27–34)
- **Evidence traced:**
  - PR #15959 (`335a20416`) fixed arbitrary path overrides by requiring `hasValidMiddlewareSecret` (`request.headers.get(ASTRO_MIDDLEWARE_SECRET_HEADER) === middlewareSecret`, where `middlewareSecret` is a per-build `crypto.randomUUID()` from `packages/integrations/vercel/src/index.ts:261`) before rewriting `url.pathname`, and added `packages/integrations/vercel/test/path-override-security.test.js:30-38` asserting that `_render` ignores `?x_astro_path=/api/private`.
  - This PR modifies `packages/integrations/vercel/src/serverless/entrypoint.ts:21-26` to add an unauthenticated fallback:
    ```ts
    let realPath = undefined;
    if(hasValidMiddlewareSecret) {
    	realPath = request.headers.get(ASTRO_PATH_HEADER)
    } else if(request.headers.get('x-vercel-isr') === '1') {
    	realPath = url.searchParams.get(ASTRO_PATH_PARAM);
    }
    ```
    When `realPath` is a string, lines 27–34 overwrite `url.pathname = realPath` and construct a new `Request` before calling `app.match(request)` (line 36) and `app.render(request, ...)` (line 58).
  - Both `_render` and `_isr` are built from the exact same `entryFile` (`packages/integrations/vercel/src/index.ts:453, 474, 499, 703`). `virtual:astro-vercel:config` (`packages/integrations/vercel/src/vite-plugin-config.ts:6-9`, `src/index.ts:307-310`) only provides `middlewareSecret` and `skewProtection`. Consequently, `entrypoint.ts` does not check whether `isr` is enabled in the adapter configuration, whether the running function is `_isr` rather than `_render`, or even whether `url.pathname` is `/_isr`.
  - Unlike `ASTRO_MIDDLEWARE_SECRET_HEADER`, `x-vercel-isr: 1` is a static, hardcoded, undocumented header value (not present in `@vercel/functions` or Vercel's documented request headers) with no build-time secret or cryptographic verification.
  - **In-process reproduction** against the built `_render` function of `test/fixtures/serverless-with-dynamic-routes` (the exact fixture from `test/path-override-security.test.js`, which has `isr` disabled):
    - `GET https://example.com/api/public?x_astro_path=/api/private` (no header) → `200 {"id":"public"}`
    - `GET https://example.com/api/public?x_astro_path=/api/private` with header `x-vercel-isr: 1` → `200 {"id":"private"}`
    - `GET https://example.com/_render?x_astro_path=/api/private` with header `x-vercel-isr: 1` → `200 {"id":"private"}`
- **Failure / Vulnerability:**
  - Any request reaching `_render` where an external client can supply `x-vercel-isr: 1` (including non-ISR deployments where `isr: false`, the default) can arbitrarily override `url.pathname` via `?x_astro_path=<target>` to invoke any server-rendered route in the Astro application.
  - This directly defeats PR #15959's path-override fix, allowing attackers to bypass path-based access controls (WAF/Firewall rules, reverse-proxy path rules, route-based auth) and — via direct `/_render?x_astro_path=<protected-route>` calls — bypass Vercel Edge Middleware (`_middleware`, `packages/integrations/vercel/src/serverless/middleware.ts:129-136`) entirely.

### Finding 2: Unvalidated `x_astro_path` on `_isr` allows invoking ISR-excluded and Edge-Middleware-protected routes and poisoning the ISR cache even if `x-vercel-isr` cannot be spoofed

- **Priority:** High
- **File:** `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24–26 (interacting with lines 27–36 and `packages/integrations/vercel/src/index.ts`, lines 451–497, 702–715)
- **Evidence traced:**
  - Even assuming Vercel's edge strictly strips client-supplied `x-vercel-isr` headers on `_render` and only injects `x-vercel-isr: 1` internally when invoking the `_isr` Prerender Function, `entrypoint.ts:24-28` unconditionally assigns `url.pathname = url.searchParams.get(ASTRO_PATH_PARAM)` without checking that the requested route is eligible for ISR or that the rewrite originated from Vercel's routing table rather than a direct client request.
  - In `packages/integrations/vercel/src/index.ts`:
    - `buildISRFolder` (lines 702–715) calls `this.buildServerlessFolder(entry, '_isr', root)` using the exact same full-application `entryFile` as `_render`, so `_isr.func` embeds and can match every server-rendered route in the app — including routes explicitly excluded via `isr.exclude` (lines 454–483), `/_image`, `/_server-islands`, and excluded routes routed to `_middleware` (line 465).
    - `buildISRFolder` writes `_isr.prerender-config.json` with `"allowQuery": ["x_astro_path"]` and `"passQuery": true` (lines 709–714; verified in `test/fixtures/isr/.vercel/output/functions/_isr.prerender-config.json`).
    - `normalizeRoutes` (line 597) places `{ "handle": "filesystem" }` as the first entry in `.vercel/output/config.json` (verified in `test/fixtures/isr/.vercel/output/config.json:4-6`). As documented at `src/index.ts:55-56` (`// Vercel routes the folder names to a path on the deployed website`), Vercel exposes `/_isr` directly at the `filesystem` phase.
  - Therefore, an external client can request `GET /_isr?x_astro_path=/api/secret` (or any other excluded/protected route) directly. Vercel matches `_isr` at `{ "handle": "filesystem" }`, allows and forwards the attacker-controlled `x_astro_path` query parameter (`allowQuery` + `passQuery`), and sets `x-vercel-isr: 1` legitimately because it is invoking `_isr`. Inside `_isr.func`, `entrypoint.ts:24-28` rewrites `url.pathname` to the attacker's path and renders that route.
  - Additionally, `url.searchParams.get(ASTRO_PATH_PARAM)` (line 25) returns the first matching parameter, so duplicate `x_astro_path` parameters (e.g., `/_isr?x_astro_path=/api/secret&x_astro_path=/one`) resolve to the first (attacker-supplied) value.
  - **In-process reproduction** against the built `_isr` function of `test/fixtures/isr` (configured with `isr: { expiration: 120, exclude: ["/two", "/excluded/[dynamic]", "/excluded/[...rest]", /^\/api/] }`):
    - `GET https://example.com/_isr?x_astro_path=/one` with `x-vercel-isr: 1` → `200` (`<h1>One</h1>`, intended ISR route)
    - `GET https://example.com/_isr?x_astro_path=/two` with `x-vercel-isr: 1` → `200` (`<h1>Two</h1>`, explicitly excluded from ISR)
    - `GET https://example.com/_isr?x_astro_path=/api/secret` with `x-vercel-isr: 1` → `200` (`OK secret`, explicitly excluded from ISR via `/^\/api/`)
    - `GET https://example.com/_isr?x_astro_path=/api/secret&x_astro_path=/one` with `x-vercel-isr: 1` → `200` (`OK secret`)
- **Failure / Vulnerability:**
  - **`isr.exclude` bypass and ISR cache poisoning / Web Cache Deception:** Routes explicitly excluded from ISR (such as dynamic `/api/*` endpoints, authenticated/user-specific pages, `/_image`, or `/_server-islands`) can be rendered via `/_isr?x_astro_path=<excluded-route>`. Because `_isr` is a Vercel Prerender Function (with `expiration: false` by default — cached indefinitely for the deployment — or `isr.expiration`), the rendered response is stored in Vercel's public ISR cache under `/_isr?x_astro_path=<excluded-route>`.
  - **Vercel Edge Middleware (`middlewareMode: 'edge'`) bypass:** When both `isr` and `middlewareMode: 'edge'` are enabled, `isr.exclude` routes are routed to `_middleware` (`src/index.ts:465-472`) to run authentication/authorization checks before forwarding to `_render`. Requesting `/_isr?x_astro_path=<excluded-route>` hits `_isr` directly at `{ "handle": "filesystem" }`, completely bypassing `_middleware`.
  - **Path-based WAF / Firewall / redirect bypass:** Upstream path-based rules only see `/_isr` as the request path rather than the target route supplied in `x_astro_path`.
