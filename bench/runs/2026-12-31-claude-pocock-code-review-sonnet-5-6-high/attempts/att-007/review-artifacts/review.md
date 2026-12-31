# Code review: `main...review-head` (withastro/astro#16079)

One commit, `71ae51338` "fix(vercel): Fix ISR path rewrite to prevent 404". The spec is the pull request body, as there is no originating issue.

## Standards

No hard violations and no baseline smells. There is one judgement call.

### 1. The new ISR path branch has no test (judgement call, documented guidance)

- **File:** `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 21–26
- **Standard:** `CONTRIBUTING.md`, "Making code testable", line 530: "Always test business logic". Lines 349–354 also advise separating that logic from infrastructure.
- **Hunk:**
  ```ts
  } else if(request.headers.get('x-vercel-isr') === '1') {
  	realPath = url.searchParams.get(ASTRO_PATH_PARAM);
  }
  ```
- **Why it matters:** this adds a second source that can override the request path, and the diff changes no tests. `packages/integrations/vercel/test/path-override-security.test.js` checks only that untrusted overrides are ignored when `x-vercel-isr` is absent. Nothing checks that the ISR rewrite works, so the 404 fix could regress unnoticed.
- **Suggested fix:** add tests showing that `x-vercel-isr: 1` with `?x_astro_path=…` resolves to the intended route, and covering what should happen for untrusted requests. Optionally, move the path resolution into a small pure function so it can be tested without building a fixture.

### Note passed to the Spec axis (not verified by the Standards reviewer)

The new branch in `packages/integrations/vercel/src/serverless/entrypoint.ts` (line 24) trusts the `x-vercel-isr` request header without checking the middleware secret. `_render` and `_isr` are built from the same entry file. If Vercel does not strip a client-supplied `x-vercel-isr`, a request to `_render` with that header and `?x_astro_path=/api/private` could override the path. The existing security tests would not catch this. How Vercel handles the header was not checked.

### Checked, no finding

- **Changeset:** `.changeset/common-cats-travel.md` is present and marks `@astrojs/vercel` as a patch, which satisfies `CONTRIBUTING.md` line 232.
- **Formatting:** lines 22–24 appear unformatted (`if(` and a missing semicolon). This is not listed as a finding because Prettier and Biome enforce it; neither was run.

`AGENTS.md` was not used as a standards source, because this review treats it as a source file only.

## Spec

The diff does the requested path rewrite, but the new condition is much broader than the spec asks for. It undoes the protection added by #15959 (`335a20416`). No requirements are missing.

### 1. High: the ISR override also applies to `_render`, and a client header alone turns it on

- **Category:** scope creep and wrong implementation
- **File:** `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24–26
- **Spec:** "we need to change the request path when serving an ISR path"
- **Why it matters:** `_isr` and `_render` are built from the same entrypoint (`src/index.ts` lines 453 and 474). The only gate is the request header `x-vercel-isr: 1`, which any client can send. Nothing checks that this is the ISR function, or even that ISR is enabled.

  This was confirmed in-process against the built `_render` function of the `serverless-with-dynamic-routes` fixture, which does not use ISR:

  | Request | Result |
  |---|---|
  | `/api/public?x_astro_path=/api/private` | `{"id":"public"}` |
  | Same URL with `x-vercel-isr: 1` | `{"id":"private"}` |

  On a deployment with edge middleware guarding `/api/private`, this request to `/_render` or to a public route served by `_render` would skip the middleware's decision about that path. For a direct `/_render` request, middleware is not involved at all. The existing test "ignores untrusted x_astro_path query param on _render" still passes only because it doesn't send the header.

  Whether Vercel's edge strips or overwrites a client-supplied `x-vercel-isr` could not be checked. Nothing in the repository says it does.
- **Suggested fix:**
  - Allow the query-parameter override only in the `_isr` function, using something fixed at build time (a separate entrypoint or a build-time flag), not a request header.
  - Alternatively, require a secret that the ISR route rewrite adds to its `dest`. It would also need to be in `allowQuery`.
  - Add a test that sends `x-vercel-isr: 1` to `_render` and expects the path to stay unchanged.

### 2. High (depends on Vercel behaviour): `_isr` renders any path, including routes excluded from ISR

- **Category:** wrong implementation
- **File:** `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 24–28
- **Spec:** "Fix a bug which prevented pages from being served by ISR" (only ISR pages need the rewrite)
- **Why it matters:** `x_astro_path` is taken as is, with no check that it names an ISR route. In the `isr` fixture, the built `_isr` function given `/_isr?x_astro_path=/two` and `x-vercel-isr: 1` returned 200 with the `/two` page, although `/two` is in `isr.exclude`.

  **Inferred:** if `/_isr` can be requested directly and Vercel adds `x-vercel-isr: 1` itself, then `/_isr?x_astro_path=/admin` would render an excluded route protected by middleware without running the middleware. The response could also be cached. This would apply even if Vercel strips client headers, so fixing finding 1 by header handling alone would not close it.
- **Suggested fix:** in the `_isr` function, serve only paths that match ISR-eligible routes (not excluded, not prerendered), and return 404 otherwise. Or use the secret from finding 1, so that only the adapter's own rewrites are accepted.

  It is also worth checking on a real deployment which value wins for `/one?x_astro_path=/two`: the client's or the rewrite's. The handler takes the first one, and Vercel's query merging could not be tested.

### The requested fix itself

With `x-vercel-isr: 1`, `_isr` returned 200 for `/one`. Without the header it returned 404. So the 404 is fixed **provided Vercel sends that header to ISR functions**. That could not be verified here; the only evidence is the PR's manual deployment, which was not opened. The PR says no tests were added, and there is no regression test for this path.

### What was run

- `node --test test/path-override-security.test.js test/isr.test.js`: 4 of 4 passed.
- A scratch script calling the built `_render` and `_isr` handlers in-process: `clone-work/probe.mjs`.
- The adapter's built `dist/serverless/entrypoint.js` matches the checked-out source, and the repository is still clean.
- Edge middleware, direct access to `/_isr` or `/_render`, and the headers Vercel sends are all inferred, since the platform was unavailable.

---

**Summary:** Standards has 1 finding (a judgement call: no test for the new ISR branch) plus 1 unverified note. Spec has 2 findings, the worst being that a client-sent `x-vercel-isr: 1` header overrides the path on `_render`, which was reproduced in-process.
