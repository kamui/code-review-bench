# Code review: `main...review-head` (withastro/astro#16079)

One commit (`71ae51338`), 2 files, +12 / −1. No originating issue exists, so the pull-request title and body served as the spec.

## Standards

No hard violations of the documented standards. `CONTRIBUTING.md` asks for a changeset, and one is present for the right package with a `patch` bump. `STYLE_GUIDE.md` and `.changeset/README.md` have no rule that this diff breaks. Two minor judgement calls:

1. **The ISR trust marker is an unnamed inline string** (judgement call; possible Primitive Obsession)
   - **Location:** `packages/integrations/vercel/src/serverless/entrypoint.ts:24`
     ```ts
     } else if(request.headers.get('x-vercel-isr') === '1') {
     	realPath = url.searchParams.get(ASTRO_PATH_PARAM);
     }
     ```
   - **Why it matters:** This header decides whether a path from the query string overrides the real one. The other headers and params in that decision are named constants in `src/index.ts:40-51`. This one is a bare literal, with no comment on who sets it or why it can be trusted. The previous commit to this file, `335a20416` ("Require trusted secret for path overrides"), removed exactly this kind of override, so a later reader can't tell that the exception is deliberate. `src/index.ts:60-62` explains that ISR functions don't receive the original path, but nothing here points to it.
   - **Suggested fix:** Add a documented constant next to the others, such as `VERCEL_ISR_HEADER = 'x-vercel-isr'`, or a named boolean such as `isIsrRequest`, like the existing `hasValidMiddlewareSecret`. Either way, add a short comment on why the query param is needed and why the header is trusted.

2. **The changeset text doesn't say what users saw** (judgement call, low priority; no documented rule covers wording)
   - **Location:** `.changeset/common-cats-travel.md:5`: `Fix vercel ISR path rewrite`
   - **Why it matters:** This text becomes the changelog entry. It names an internal mechanism, while the commit title mentions the actual symptom (404s). Other pending changesets describe the visible problem, for example "Fixes server islands returning 404 in production…".
   - **Suggested fix:** For example, "Fixes a regression where routes served by ISR returned a 404".

Spacing in `if(` and the missing semicolon on line 23 are left to the formatter and not counted.

## Spec

The fix does what the PR asks in the basic case. With `x-vercel-isr: 1`, the built `_isr` handler returns the page for `/one`; without the header it returns a 404. The existing `path-override-security.test.js` and `isr.test.js` pass (4 of 4), but neither covers the new branch. There is no scope creep. Two findings:

1. **The rewrite trusts a request header, so it also applies outside ISR and reopens what #15959 closed** (category c: implementation looks wrong; severity: high)
   - **Location:** `packages/integrations/vercel/src/serverless/entrypoint.ts:24-26`
   - **Spec line:** "we need to change the request path when serving an ISR path"
   - **Why it's wrong:** `request.headers.get('x-vercel-isr') === '1'` is request data, not proof that the `_isr` function is running. The same entrypoint is built into both `_render` and `_isr`, and into projects that don't use ISR at all.
   - **Verified by calling the built handlers in-process:**

     | Function | Fixture | Request | Result |
     |---|---|---|---|
     | `_render` | `serverless-with-dynamic-routes` (no ISR) | `/api/public?x_astro_path=/api/private` | `{"id":"public"}` |
     | `_render` | same | same URL plus `x-vercel-isr: 1` | `{"id":"private"}` |
     | `_render` | `isr` | `/api?x_astro_path=/two` plus the header | serves page `/two` |

     The changeset for #15959 (`335a20416`) says override values are "only applied when the trusted middleware secret is present". Its regression test still passes only because it never sends the new header.
   - **Not verified:** Whether Vercel strips or overwrites a client-supplied `x-vercel-isr`. If it does, this isn't exploitable in production. Nothing in the clone documents that. Whether Vercel always sends exactly `1` on ISR calls rests on the author's manual deployment.
   - **Why it matters:** If the header reaches the function, a caller can request an allowed URL and have a different route rendered. That bypasses path-based controls in front of the function, such as firewall rules or edge middleware. Every deployment using the adapter's server output is affected, not just those with ISR.
   - **Suggested fix:** Decide from something the caller doesn't control. Options are a build-time marker that exists only in the `_isr` function, or requiring `url.pathname === '/_isr'`, the destination the adapter generates (`ISR_PATH`, `src/index.ts:63`); confirm the pathname option on Vercel. Either option still lets a direct request to `/_isr?x_astro_path=...` choose the path, so consider also rejecting targets that aren't ISR routes, such as those in `isr.exclude`. Add a test that sends a spoofed `x-vercel-isr` header to `_render`.

2. **ISR requests with a body throw instead of being served** (category a: partial; severity: low)
   - **Location:** `packages/integrations/vercel/src/serverless/entrypoint.ts:27-33`
   - **Spec line:** "made any route served by ISR result in a 404"
   - **Verified:** A `POST` with a body to `/_isr?x_astro_path=/one` plus the header throws `RequestInit: duplex option is required when sending a body.` The rebuilt `Request` passes `body: request.body` without `duplex: 'half'`. The faulty code predates this diff, but the new branch makes it reachable for ISR requests.
   - **Not verified:** Whether Vercel sends POSTs for ISR routes to this function with the header set.
   - **Why it matters:** If it does, form posts and API routes under ISR would fail with a server error instead of a 404.
   - **Suggested fix:** Add `duplex: 'half'` when rebuilding a request that has a body.

**Summary:** Standards has 2 findings, both judgement calls; the worst is the unnamed, uncommented `x-vercel-isr` trust check. Spec has 2 findings; the worst is that the ISR rewrite can be triggered on `_render` by a request header, reopening the path override that #15959 closed.
