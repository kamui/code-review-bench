# Security & Correctness Audit — `withastro/astro#16079`

**Reviewed diff:** `main...review-head` (`b089b904f1ed578e9edaefd129bf9843120a808f..71ae513388df11d7dad6b1e0077c402ad03d0d62`)  
**Changed files:**
- `packages/integrations/vercel/src/serverless/entrypoint.ts` (+7 / -1)
- `.changeset/common-cats-travel.md` (+5 / -0)

---

## Findings

### 1. Spoofable `x-vercel-isr: 1` header reintroduces arbitrary path override on `_render` across all SSR deployments (bypassing PR #15959)

- **Priority:** High (Critical Security Regression)
- **Location:** `packages/integrations/vercel/src/serverless/entrypoint.ts:21-26` (interacting with lines `27-36`, `58` and `packages/integrations/vercel/src/index.ts:450-453, 474, 499, 597`)
- **Evidence traced:**
  - In `packages/integrations/vercel/src/serverless/entrypoint.ts:21-26`, the PR replaces the `hasValidMiddlewareSecret`-only path override gate from PR #15959 (`335a20416`) with:
    ```ts
    let realPath = undefined;
    if(hasValidMiddlewareSecret) {
    	realPath = request.headers.get(ASTRO_PATH_HEADER)
    } else if(request.headers.get('x-vercel-isr') === '1') {
    	realPath = url.searchParams.get(ASTRO_PATH_PARAM);
    }
    ```
    When `realPath` is a string, lines `27-34` overwrite `url.pathname = realPath` and rebuild `request` before calling `app.match(request)` (line `36`) and `app.render(request, ...)` (line `58`).
  - Both `_render.func` (standard SSR) and `_isr.func` (ISR) are built from the exact same `entrypoint.ts` (`packages/integrations/vercel/src/index.ts:450-453, 474, 499`). `entrypoint.ts` does not check whether ISR is enabled in the build configuration (default `isr = false` at `index.ts:233`), does not distinguish `_render` from `_isr`, and does not even check `url.pathname === '/_isr'`.
  - Unlike `hasValidMiddlewareSecret` (which verifies a per-build `crypto.randomUUID()` secret generated in `index.ts:261` and injected via `virtual:astro-vercel:config`), the new branch trusts a plain, static, undocumented header (`x-vercel-isr: 1`) with no cryptographic authentication. `x-vercel-isr` is not set anywhere in `@astrojs/vercel` and is not listed among Vercel's documented platform-managed request headers in `@vercel/functions`.
  - **In-process verification** against the built `_render` handler of `packages/integrations/vercel/test/fixtures/serverless-with-dynamic-routes/` (which has `isr` disabled, i.e., no `_isr` function):
    - `GET https://example.com/api/public?x_astro_path=/api/private` without the header returns `200 {"id":"public"}` (matching `test/path-override-security.test.js:30-38`).
    - `GET https://example.com/api/public?x_astro_path=/api/private` with header `x-vercel-isr: 1` returns `200 {"id":"private"}`.
    - `GET https://example.com/_render?x_astro_path=/api/private` with header `x-vercel-isr: 1` returns `200 {"id":"private"}`.
- **Failure / Vulnerability:**
  - Directly bypasses the security fix introduced in PR #15959 (`335a20416`) on **every** `@astrojs/vercel` SSR deployment — including deployments where `isr` is disabled (`isr: false`).
  - Any caller able to send `x-vercel-isr: 1` and `?x_astro_path=<target>` to `_render` can arbitrarily rewrite the matched Astro route:
    1. **Vercel Firewall / WAF / path-based access-control bypass:** Requesting a public path such as `/api/public?x_astro_path=/api/private` with `x-vercel-isr: 1` presents `/api/public` to external path-based firewall/WAF/CDN rules while Astro matches and renders `/api/private`.
    2. **Vercel Edge Middleware (`middlewareMode: 'edge'`) bypass:** `normalizeRoutes` (`packages/integrations/vercel/src/index.ts:597`) emits `{ "handle": "filesystem" }` as the first rule in `.vercel/output/config.json`, making `/_render` directly routable ahead of `_middleware`. Sending `GET /_render?x_astro_path=/protected` with `x-vercel-isr: 1` invokes `_render.func` directly, completely skipping `_middleware.func` (and any authentication/authorization checks implemented in edge middleware) while rendering `/protected`.
  - The existing regression test in `packages/integrations/vercel/test/path-override-security.test.js` does not send `x-vercel-isr: 1` and therefore fails to catch this bypass.

---

### 2. Unauthenticated `x_astro_path` on `_isr` bypasses `isr.exclude`, Edge Middleware, and Firewall rules and enables ISR cache poisoning even without spoofing `x-vercel-isr`

- **Priority:** High (Security Vulnerability)
- **Location:** `packages/integrations/vercel/src/serverless/entrypoint.ts:24-26` (interacting with `packages/integrations/vercel/src/index.ts:63, 454-497, 597, 702-715`)
- **Evidence traced:**
  - Even under the assumption that Vercel's edge strictly strips client-supplied `x-vercel-isr` headers and injects `x-vercel-isr: 1` exclusively on genuine `_isr` prerender invocations, `entrypoint.ts:24-26` blindly trusts the unauthenticated `url.searchParams.get(ASTRO_PATH_PARAM)` (`x_astro_path`) query parameter without verifying that it came from an internal Vercel route rewrite or enforcing `isr.exclude`.
  - In `packages/integrations/vercel/src/index.ts`:
    - `normalizeRoutes` (line `597`) places `{ "handle": "filesystem" }` first in `.vercel/output/config.json` — ahead of all `isr.exclude` routes (lines `454-473`) and ahead of `_middleware` (lines `465, 510-516`). Verified in the generated `packages/integrations/vercel/test/fixtures/isr/.vercel/output/config.json`.
    - `buildISRFolder` (lines `702-715`) emits `.vercel/output/functions/_isr.func` and `_isr.prerender-config.json` with `"allowQuery": ["x_astro_path"]` and `"passQuery": true`.
    - Because `_isr` is a filesystem function with `allowQuery: ["x_astro_path"]`, an external client can request `GET https://example.com/_isr?x_astro_path=<any-route>` directly with **no spoofed headers**. Vercel matches `{ "handle": "filesystem" }` to `_isr.func`, passes the client's `x_astro_path` query parameter, and sets `x-vercel-isr: 1` itself; `entrypoint.ts:24-34` then rewrites `url.pathname` to the attacker-chosen route and renders it.
    - Additionally, on rewritten ISR routes (`dest: '/_isr?x_astro_path=$0'`, `index.ts:63`), `url.searchParams.get(ASTRO_PATH_PARAM)` returns only the **first** `x_astro_path` parameter; if duplicate parameters are present with the client-supplied value first (`/_isr?x_astro_path=/api/secret&x_astro_path=/one`), `entrypoint.ts` rewrites to `/api/secret` instead of `/one`.
  - **In-process verification** against the built `_isr` handler of `packages/integrations/vercel/test/fixtures/isr/` (configured with `isr.exclude: ["/two", "/excluded/[dynamic]", "/excluded/[...rest]", /^\/api/]`), simulating Vercel's own `x-vercel-isr: 1` header:
    - `GET https://example.com/_isr?x_astro_path=/two` returns `200` rendering `/two` (excluded from ISR).
    - `GET https://example.com/_isr?x_astro_path=/api/secret` returns `200 OK secret` (excluded from ISR).
    - `GET https://example.com/_isr?x_astro_path=/excluded/admin` returns `200` rendering `/excluded/[dynamic]` (excluded from ISR).
    - `GET https://example.com/_isr?x_astro_path=/api/secret&x_astro_path=/one` returns `200 OK secret`.
- **Failure / Vulnerability:**
  - **`isr.exclude` bypass and ISR cache poisoning / sensitive response caching:** Routes explicitly excluded from ISR (such as `/api/*`, dynamic per-user pages, or authenticated routes) can be rendered through `_isr.func` via `/_isr?x_astro_path=<excluded-route>`. Because `_isr` is a Vercel Prerender function with `allowQuery: ["x_astro_path"]`, Vercel caches the rendered output in its shared CDN ISR cache under that query key, enabling cache poisoning or serving cached sensitive/dynamic responses across users.
  - **Vercel Edge Middleware (`middlewareMode: 'edge'`) bypass:** When `isr` is combined with `middlewareMode: 'edge'`, excluded routes are directed to `dest: '_middleware'` (`index.ts:465`), whereas `/_isr` is directly reachable through `{ "handle": "filesystem" }` before `_middleware`. Requesting `/_isr?x_astro_path=/protected` bypasses `_middleware` completely and renders `/protected` directly.
  - **Vercel Firewall / WAF / path-based access-control bypass:** External firewall or path-based rules protecting `/api/*` or `/admin` observe pathname `/_isr` rather than the target route, allowing unauthorized access to internal routes.
