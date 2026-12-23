# Thermo-nuclear review: withastro/astro#16079

Range: `b089b904f..71ae51338` (`packages/integrations/vercel/src/serverless/entrypoint.ts` and a changeset).

The ISR fix does what it says when the built handler is called in-process: `/_isr?x_astro_path=/one` returns 404 without `x-vercel-isr: 1` and 200 with it. The problem is what else the new branch allows. It undoes part of the path-override hardening from #15959 (released in 10.0.2), whose changeset said overrides are applied only when the trusted middleware secret is present. I found two actionable issues. Both depend on how Vercel's platform behaves, which I could not test here.

## Findings

### 1. [Medium] A direct `/_isr?x_astro_path=…` request can select any route, including `isr.exclude` routes

`packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24-26

The new branch takes the render path from the `x_astro_path` query value whenever `x-vercel-isr` is `1`. That header says (at most) that the request is an ISR invocation. It does not show that the query value came from the adapter's own `^route$` → `/_isr?x_astro_path=$0` rewrite, and the target is not checked against the routes that were meant to be served by ISR.

The generated `config.json` starts with `{ "handle": "filesystem" }`, so `/_isr` should be addressable directly as a function. If Vercel marks such a direct request with `x-vercel-isr: 1`, as it must for the rewritten requests for this fix to work, the caller chooses the page and needs to forge nothing.

In-process, using the `isr` test fixture, the `_isr` function with that header returned 200 for `/two` and `/api/secret`. Both are listed in `isr.exclude`, and the build routes them to `_render` only.

The result is that anything enforced on the public URL before the function runs (Vercel Firewall rules, `vercel.json` rules, routing middleware matched on `/admin` and the like) sees `/_isr`, while Astro renders `/admin`. Excluded routes can also be rendered through the cached function, against the purpose of `exclude`. Astro middleware bundled in the function still runs, against the rewritten path, so this does not by itself bypass auth done there.

Remedy: refuse override targets that are not ISR-eligible (excluded routes at least). That alone does not stop direct access to ISR routes around path rules. For that, the function needs proof that the rewrite produced the value, for example a build-time secret carried in the route's `dest`, checked on a preview deployment because it interacts with `allowQuery`.

### 2. [Medium] The override is also active in `_render` and in deployments without ISR, gated only on a request header

`packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24-26

`_render` and `_isr` are built from the same entrypoint, and the `else if` does not check which function it is in or whether `isr` is enabled. `_render` is not an ISR function, so nothing in the adapter expects `x-vercel-isr` there, and the only thing stopping a client from supplying it is Vercel removing or overwriting it on incoming requests. I found nothing in this repository that establishes that it does.

In-process, using the `serverless-with-dynamic-routes` fixture (no ISR configured), `GET /api/public?x_astro_path=/api/private` returned `{"id":"public"}` without the header and `{"id":"private"}` with `x-vercel-isr: 1`. `/_render?x_astro_path=/api/private` with the header also returned `private`.

If Vercel passes the client's header through, every server-output deployment of the adapter, whether or not it uses ISR, is again open to the override #15959 closed: a request for an allowed URL renders a blocked one, getting past path-based rules in front of the function. The existing `path-override-security.test.js` sends no `x-vercel-isr` header, so it still passes.

Remedy: apply the query override only when ISR is enabled for the build (passed through `virtual:astro-vercel:config`) and the request is for the `_isr` function (`url.pathname === '/_isr'`, after confirming on a deployment that this is what the function receives). Add a test that sends `x-vercel-isr: 1` to `_render`.

## Question for the author

- For an ISR page, what does `/_isr` receive if the client adds its own `x_astro_path`, as in `/one?x_astro_path=/admin`? `url.searchParams.get` takes the first value. If Vercel keeps the client's value ahead of the route's `$0`, the public page URL itself selects the rendered route. Please check this on a preview deployment.

## Verification

- `node --test test/path-override-security.test.js test/isr.test.js`: 4 passed.
- `node --test test/edge-middleware.test.js`: 3 passed, 2 skipped. I then called that fixture's `_render` and confirmed that the Astro middleware runs there too.
- Scratch probes called the built handlers in-process. No test in the two files above covers the new `x-vercel-isr` branch.
- Not verified: whether Vercel serves `/_isr` directly, sets `x-vercel-isr` on such requests, strips a client-supplied copy, or how it merges query strings.
- I found no developer-experience or feature-gate problems in the diff.
