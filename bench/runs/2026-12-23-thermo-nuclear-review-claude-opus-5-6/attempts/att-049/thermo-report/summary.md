# Thermo-nuclear review: withastro/astro#16079

Range reviewed: `b089b904f..71ae51338` (`main...review-head`), 2 files.

The change does what it sets out to do for GET. The built `_isr` handler returns 200 for `/_isr?x_astro_path=/one` when `x-vercel-isr: 1` is present, and 404 without it. The way it decides to trust the path parameter is the problem: it undoes the security fix released in `@astrojs/vercel` 10.0.2. ISR requests with a body also still fail.

## Findings

### 1. [High] A client-supplied `x-vercel-isr` header re-enables the untrusted path override on every Vercel deployment

File: `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24-26

`x-vercel-isr` is an ordinary request header with a fixed, public value, and the entrypoint treats it as proof that `x_astro_path` came from the adapter's own route table. The same entrypoint is bundled into both `_render` and `_isr`, so the new branch is live in projects that never enabled ISR. Commit `335a20416` (#15959, released in 10.0.2) had restricted overrides to callers holding the build-time middleware secret. This branch accepts them again from anyone who adds one header.

Evidence, from calling the built handlers in-process:

- In the repository's own security fixture (`serverless-with-dynamic-routes`, no ISR), `GET /api/public?x_astro_path=/api/private` returns `{"id":"public"}`. Adding `x-vercel-isr: 1` returns `{"id":"private"}`. The existing security test still passes only because it never sends that header.
- In a scratch ISR project with `exclude: ['/private']`, `GET /public?x_astro_path=/private` with the header renders `/private` from `_render`. With the new branch disabled, the same request renders `/public`.
- `GET /_isr?x_astro_path=/private` with the header also renders the excluded `/private` route; with the branch disabled it is a 404. The generated `config.json` puts `handle: filesystem` first, so `/_isr` can be requested by its own path. On that route the platform supplies the header itself, so stripping client copies would not close this case.

Failure: a request whose visible path is `/public` is served as `/private`. Controls that match on the request path before the function runs, such as Vercel Firewall rules or path-based rate limits, see the wrong path and can be bypassed. Through `/_isr`, a route listed in `isr.exclude` is also rendered by the cached function it was meant to stay out of. Astro middleware is not bypassed: in both classic and edge modes it re-ran in the function against the rewritten path and returned its 401. I could not test whether Vercel's proxy removes a client-sent `x-vercel-isr`; nothing in the adapter relies on or enforces that.

Fix: do not use the header as the trust signal. Accept the parameter only when the incoming pathname is the ISR function's own (`/_isr`), which stops the override on `_render`. Then check that the target resolves to a route the build actually sent to ISR, so a direct `/_isr` request cannot reach excluded routes. Add handler-level tests for a spoofed header on `_render`, an excluded target on `_isr`, and a normal ISR request; `isr.test.js` only checks generated config, which is why the original 404 regression was not caught.

### 2. [Medium] Requests with a body to an ISR route now throw instead of rendering

File: `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24-33

The new branch sends ISR requests into the existing `new Request(url, { method, headers, body: request.body })` rewrite. `request.body` is a stream, and Node requires `duplex: 'half'` when a stream is passed as a body. The edge middleware path did not expose this because its `fetch` to `_render` forwards neither the method nor the body.

Evidence: with a page exporting `POST`, `POST /_isr?x_astro_path=/public` with `x-vercel-isr: 1` throws `RequestInit: duplex option is required when sending a body.` on Node 24. The exception is raised before `app.render`, so Astro's error handling never sees it. Without the header, the same request is a 404, as it was before this change. Calling the handler with `POST /public` directly returns 200.

Failure: the 404 fix covers only requests without a body. Form posts, Astro Actions and `POST` endpoints on routes sent to `_isr` still fail, as an uncaught function error when the header is present and as a 404 when it is not. Every on-demand route not listed in `isr.exclude` is sent to `_isr`, so turning on `isr: true` affects all of them.

Fix: pass `duplex: 'half'` when rebuilding a request that has a body, and add a POST case to the ISR handler tests.

## What was checked

- Focused tests: `path-override-security`, `isr` and `edge-middleware` ran with 7 passed, 0 failed, 2 skipped (already marked skip).
- "Before" results came from a copy of the built functions with only the new branch disabled, not from a separate build of `main`.
- `ASTRO_LOCALS_HEADER` still returns 403 without the middleware secret, and requests carrying the secret still take the header path as before.
- No environment variables, scripts, ports, public options or feature gates change. The changeset is a valid patch bump for the right package.
- Not testable here: Vercel's proxy, firewall and ISR cache, including how it merges a visitor's own `x_astro_path` with the routed one. When both are present, the handler uses the first.
