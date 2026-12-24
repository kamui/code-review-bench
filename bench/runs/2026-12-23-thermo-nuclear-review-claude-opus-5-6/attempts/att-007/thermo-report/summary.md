# Thermo-nuclear review: withastro/astro#16079

Reviewed `b089b904f..71ae51338`: the Vercel serverless entrypoint and its changeset.

The change does fix what it targets. In-process, the built `_isr` handler returns 200 for `/_isr?x_astro_path=/one` with `x-vercel-isr: 1`, and 404 with the new branch disabled. But it does so by trusting a header any client can send, which reopens the path override closed a week earlier. I would not merge it in this form.

## Findings

### [High] Any caller can again choose which route is rendered by sending `x-vercel-isr: 1` and `?x_astro_path=`

`packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24-26

**What changed.** The new `else if` applies the `x_astro_path` query parameter to `url.pathname` whenever the request carries `x-vercel-isr: 1`. That is a constant, public value in an ordinary request header, not a secret. Commit `335a20416` (#15959), the parent fix this PR amends, removed exactly this query override because untrusted callers could use it ("override values are only applied when the trusted middleware secret is present"). This branch undoes that for anyone who adds one header.

**Evidence.** `VercelBuilder.buildServerlessFolder` packages the same entry for both `_render` and `_isr`, so the branch is also live in `_render`, including on sites that never enabled `isr`. I built a project without ISR and called the built `_render` handler with `GET /api/public?x_astro_path=/api/private` and `x-vercel-isr: 1`. It returned `private`. With only the new branch disabled in a copy of the same bundle, the same request returned `public`. The existing `path-override-security.test.js` still passes because it never sends the header.

**A second route that needs no forged header.** On sites with ISR, the generated `config.json` starts with `handle: filesystem`, so `/_isr` is itself an addressable function path. A direct request to `/_isr?x_astro_path=/admin` reaches the ISR function, where the platform supplies the header this branch relies on. Nothing checks that the requested path is an ISR route: the built `_isr` handler also rendered `/api/private`, a route listed in `isr.exclude`. Excluded routes can therefore be run through the function that has a prerender (cache) config.

**Impact.** Vercel firewall rules, or a project's own platform-level routing middleware, see `/api/public` or `/_isr` while Astro renders the protected route. A path-based block or access rule at that layer is bypassed. Astro's own `onRequest` middleware is not bypassed: it runs again in the function on the rewritten path, and my `/admin` guard still returned 401. The exposure is to sites that rely on platform-level path rules.

**Limit of verification.** Vercel's proxy was not available, so I could not check whether it strips a client-supplied `x-vercel-isr`. If it does, the `_render` variant is closed on Vercel, but the direct `/_isr` variant does not depend on that. Nothing in the repository establishes that the header is trusted.

**Suggested fix.** Do not treat the header as authentication. Give the ISR function its own build-time identity so `_render` never reads the query parameter, and in the ISR function accept only paths that match a route actually assigned to `_isr` (on-demand and not excluded). Add tests for `_render` with a forged header, `_isr` with a valid path, and `_isr` with an excluded path.

### [Medium] The restored ISR rewrite throws for any request with a body

`packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24-33

**What changed.** The new branch sends ISR requests into the existing `new Request(url, { method, headers, body: request.body })` call. `request.body` is a stream, and Node requires `duplex: 'half'` when constructing a request from one. At the merge-base only the generated edge middleware could reach this call, and it forwards no method or body, so the missing option was harmless. The new branch is the first caller at this head that can carry a body.

**Evidence.** I called the built `_isr` handler with `POST /_isr?x_astro_path=/form`, `x-vercel-isr: 1` and a one-character body. It threw `RequestInit: duplex option is required when sending a body.` before route matching. `GET` on an ISR page returned 200. With the new branch disabled, the same POST returned the 404 this PR sets out to fix.

**Impact.** With `isr: true`, every on-demand route except `_image` and `_server-islands` is sent to `_isr`, including API endpoints and pages that accept form posts. For those routes the fix turns a 404 on POST, PUT or PATCH with a body into an uncaught exception instead of a working response. This applies where Vercel passes the body through to the ISR function, which I could not exercise here.

**Suggested fix.** Pass `duplex: 'half'` when a body is present, and add a POST case to the ISR tests.

## What was checked

- Ran `test/path-override-security.test.js` and `test/isr.test.js`: 4 of 4 pass. Neither calls the `_isr` handler, so no automated test covers the new branch or the 404 it fixes.
- Built a scratch project with `middlewareMode: 'edge'`, with and without ISR, and called the generated handlers directly.
- Traced the route table, the prerender config, the edge middleware template and the middleware-secret branch. Requests with a valid secret behave as before, and `x-astro-locals` without the secret is still rejected with 403.
- No developer-experience break or feature-gate leak found. The patch-level changeset is appropriate.
- Not checked: behaviour on Vercel itself (proxy header handling, firewall, ISR cache).
