# Review of withastro/astro#16079: "fix(vercel): Fix ISR path rewrite to prevent 404"

Range `b089b904f..71ae51338`: one source file (`packages/integrations/vercel/src/serverless/entrypoint.ts`) and one changeset.

**Verdict: do not merge as written.** The change restores ISR path rewriting, but it also reopens the unauthenticated path override that #15959 (`335a20416`) closed. There are two actionable findings.

## 1. [P1, High, security] A client-sent `x-vercel-isr: 1` header turns the path override back on, on every function

`packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 21-26

```ts
if(hasValidMiddlewareSecret) {
	realPath = request.headers.get(ASTRO_PATH_HEADER)
} else if(request.headers.get('x-vercel-isr') === '1') {
	realPath = url.searchParams.get(ASTRO_PATH_PARAM);
}
```

The new branch trusts a request header with a fixed, guessable value. Anyone who sends it can choose which route is rendered through `?x_astro_path=`, without knowing the middleware secret.

The branch is not limited to the ISR function. `_render` and `_isr` are built from the same entry file (`src/index.ts:453`, `474`, `499`), so `_render` honours the header too. That includes deployments with `isr: false`, the default, which never needed this fix.

**Evidence.** I called the built handler from the `serverless-with-dynamic-routes` fixture, which does not use ISR:

| Request | Headers | Response |
| --- | --- | --- |
| `/api/public?x_astro_path=/api/private` | none | `{"id":"public"}` |
| `/api/public?x_astro_path=/api/private` | `x-vercel-isr: 1` | `{"id":"private"}` |
| `/_render?x_astro_path=/api/private` | `x-vercel-isr: 1` | `{"id":"private"}` |

The existing `path-override-security.test.js` still passes, as does `isr.test.js` (4/4), because neither sends this header.

**What this breaks.** Any control applied to the request path in front of the function can be skipped. With `middlewareMode: 'edge'`, a direct request to `/_render?x_astro_path=/admin` does not go through the edge middleware that guards `/admin`, and `_render` renders `/admin` anyway. `_render` is publicly reachable; the edge middleware itself calls it by URL (`src/serverless/middleware.ts:129`). Vercel firewall or path-based rules are bypassed the same way. Astro middleware in `classic` mode still runs, and sees the rewritten path.

**Limit of this check.** I could not test whether Vercel's platform strips or overwrites a client-supplied `x-vercel-isr`. The handler itself does not defend against it, and nothing in the repository or the PR body shows that the platform does.

**Direction for a fix.** Do not let a request header alone establish trust. Make the query-parameter override something only the `_isr` function can do, decided at build time (its own entrypoint or a per-function marker), so that `_render` never accepts it. This does not by itself close finding 2.

## 2. [P2, security] `/_isr?x_astro_path=…` can render any route, including ones excluded from ISR

`packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24-25

The override accepts whatever path is in the query string. It never checks that the path is one the adapter actually sends to ISR.

`_isr` is itself a public path. The PR depends on Vercel adding `x-vercel-isr: 1` when it invokes that function. If it does so for a direct request to `/_isr`, which I could not test against the platform, the caller needs no forged header: `/_isr?x_astro_path=/excluded/secret` is enough.

**Evidence.** In the `isr` fixture, `/excluded/[dynamic]` is listed in `isr.exclude` and is routed to `_render`. Calling the built `_isr` handler with `/_isr?x_astro_path=/excluded/secret` and the header returned 200 with that excluded page's HTML.

**What this breaks.** With ISR and edge middleware together, excluded routes are the ones sent through `_middleware` (`src/index.ts:465`). These are typically the authenticated or per-user pages. Requesting them through `/_isr` skips the edge middleware, and the response goes through the ISR function, which caches it. At the merge-base this request did not rewrite the path, so this change is what opens it.

**Direction for a fix.** Inside `_isr`, apply the override only when the path matches a route that is actually configured for ISR: on-demand, and not matched by `isr.exclude`. Reject anything else. Add a regression test for this case and one for `_render` receiving `x-vercel-isr: 1`.
