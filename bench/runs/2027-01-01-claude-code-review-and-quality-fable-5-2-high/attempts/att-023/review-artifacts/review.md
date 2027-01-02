## Review: fix(vercel): Fix ISR path rewrite to prevent 404 (withastro/astro#16079)

**Verdict: Request changes.** The change does make the ISR function render the right page again, but it does so by re-enabling the query-param path override that #15959 removed as a security fix, behind a header check that is not a secret. One Critical and one Required finding block the merge.

**Reviewed ref:** `review-head` at `71ae513388df11d7dad6b1e0077c402ad03d0d62`, against merge-base `b089b904f1ed578e9edaefd129bf9843120a808f` (local `main`). `git status --short` was empty before and after the checks, and `git rev-parse HEAD` matched the PR head.

**Size:** 2 files, +12 / −1. One logical change; `entrypoint.ts` is 72 lines.

### Context

#15959 restricted path overrides in the serverless entrypoint to requests carrying the middleware secret. ISR routes are rewritten by Vercel to `/_isr?x_astro_path=$0` and never carry that secret, so every ISR route started returning 404. This PR reads `x_astro_path` again when the request has `x-vercel-isr: 1`.

### Findings

1. **Critical:** `packages/integrations/vercel/src/serverless/entrypoint.ts:24-25` — **regression introduced by this change.** The `x_astro_path` query override is honoured again, and the only gate is a request header that carries no secret. #15959 ("Require trusted secret for path overrides") removed exactly this override; this change puts it back for any request that has `x-vercel-isr: 1`.

Measured against the built handlers at head (in-process, see Verification):

| Request | Rendered route |
| --- | --- |
| `_render`, `/api/public?x_astro_path=/api/private` | `{"id":"public"}` |
| same, plus `x-vercel-isr: 1` | `{"id":"private"}` |
| `_isr`, `/_isr?x_astro_path=/excluded/foo`, plus header (route is in `isr.exclude`) | 200, the excluded page |
| `_isr`, `/_isr?x_astro_path=/api/foo`, plus header (route is in `isr.exclude`) | 200, `OK foo` |

Two consequences:

1. `_render` and `_isr` are built from the same entry (`src/index.ts:453`, `:474`), so the new branch is live in `_render` on every deployment, with or without ISR. Whether a client can reach it depends on Vercel stripping a client-sent `x-vercel-isr` header. The PR gives no evidence that it does, and I could not check it here (no platform access).
2. Even if Vercel strips the header, `/_isr` is a function path a client can request directly. `/_isr?x_astro_path=<any on-demand route>` would then be an ISR invocation carrying the platform's own header, and the function renders whatever route the query names. That includes routes listed in `isr.exclude` and routes that the route table sends through `_middleware`, so edge middleware never runs for them and the response goes into the ISR cache. I did not confirm direct reachability on Vercel either; the handler behaviour above is confirmed.

Suggested fix: keep the ISR override but make the function check what the route table would have allowed, instead of trusting the caller.
- Only read the param when the incoming pathname is the ISR function path (`/_isr`), so `_render` can never take a query override.
- Emit the ISR-eligible route patterns (or the `isr.exclude` list) through `virtual:astro-vercel:config` and refuse an `x_astro_path` that does not match one. Then a direct `/_isr?x_astro_path=/one` is equivalent to requesting `/one`.
- Alternatively, put a build-time secret in the ISR route `dest` and compare it in the function, as the middleware path does. #15959 had a commit "remove ISR secret plumbing", so check why that was dropped first.

2. `packages/integrations/vercel/src/serverless/entrypoint.ts:21-26` — **regression introduced by this change (missing test).** No test reaches the new branch. Nothing in `packages/integrations/vercel/test` sends `x-vercel-isr`, and `test/isr.test.js` only asserts the generated config and routes, never the handler. That is how #15959 shipped a 404 on every ISR route with a green suite, and this fix can be reverted the same way without a failure.

Add handler-level cases next to the existing ones in `test/path-override-security.test.js` (it already has `loadFunctionModule`):
- `_isr` from the `isr` fixture, `/_isr?x_astro_path=/one` with `x-vercel-isr: 1`, expects 200 and the "One" page. This is the regression test for the bug being fixed.
- `_render`, `/api/public?x_astro_path=/api/private` with `x-vercel-isr: 1`, expects `public`. This fails at head today (see the Critical comment) and pins the trust boundary once that is fixed.
- `_isr` with an `isr.exclude` route in `x_astro_path`, expects it not to be rendered.

3. **Consider:** `packages/integrations/vercel/src/serverless/entrypoint.ts:24` — `'x-vercel-isr'` is a bare string literal for platform behaviour the PR does not cite. The sibling headers are named constants in `src/index.ts:44-51`, and `ISR_PATH` there carries a comment saying the behaviour is undocumented. Do the same here: a named constant plus a comment with where the header comes from.

Question for the author: is the header present on every ISR invocation, including background revalidation after `expiration` and on-demand revalidation with `x-prerender-revalidate`? The manual test covers one first request. If any invocation type lacks the header, that request falls through to the 404 route (confirmed in-process: `_isr?x_astro_path=/one` without the header returns 404) and Vercel may cache that 404 for the ISR entry.

4. **Optional:** `packages/integrations/vercel/src/serverless/entrypoint.ts:21` — `let realPath = undefined;` has no annotation, so it is an implicit `any` that only control-flow narrowing keeps honest. The line it replaces was a `const` of type `string | null`. `let realPath: string | null = null;` states the boundary and keeps the `typeof realPath === 'string'` check meaningful.

5. **Optional:** `packages/integrations/vercel/src/serverless/entrypoint.ts:28-29` — **pre-existing, not introduced here** (the lines are unchanged; the behaviour existed before #15959 and becomes reachable again with this change). Only the pathname is rewritten, so the request handed to `app.render` is `/one?x_astro_path=/one`. Pages served by ISR see the internal param in `Astro.url.search` and `Astro.request.url`. Adding `url.searchParams.delete(ASTRO_PATH_PARAM)` in the ISR branch would keep the adapter's plumbing out of user code.

6. **Nit:** `packages/integrations/vercel/src/serverless/entrypoint.ts:22-24` — formatting differs from the rest of the file: `if(` and `else if(` without a space, and line 23 has no semicolon. The repo's format job will rewrite these; running the formatter before pushing avoids a follow-up `[ci] format` commit.

7. **Nit:** `.changeset/common-cats-travel.md:5` — "Fix vercel ISR path rewrite" does not tell a user reading the changelog what was broken. Other changesets in `.changeset/` use a present-tense sentence about the user-visible effect, for example: "Fixes a regression where routes served by ISR returned a 404".

### Axes

- **Correctness:** the intended fix works in-process: `_isr?x_astro_path=/one` with the header returns the "One" page, and without it returns 404 (the merge-base behaviour). It depends on an uncited platform header (finding 3).
- **Readability:** small and easy to follow; one implicit `any`, one magic string, formatting nits (findings 3, 4, 6).
- **Architecture:** the branch sits in the entry shared by `_render` and `_isr`, so ISR-only behaviour is live in both functions (finding 1).
- **Security:** finding 1. This is the axis that decides the verdict.
- **Performance:** no concerns; one header read and one query read per request.

### Verification

- Author's story: no automated test added; manual check on a Vercel deployment (one ISR page no longer 404s). No evidence about who can set `x-vercel-isr` or about revalidation requests.
- Ran `node --test test/path-override-security.test.js test/isr.test.js` from `packages/integrations/vercel` at the reviewed ref: 4 tests, 4 pass, 0 fail. Neither suite executes the new branch.
- Ran a scratch probe (kept in the private work directory, not in the clone) that calls the built `_render` and `_isr` handlers of the `serverless-with-dynamic-routes` and `isr` fixtures in-process. Results are the table in finding 1 plus the two correctness results above. `x-vercel-isr: true` does not trigger the override; only the exact value `1` does.
- **Condition inversion experiment: not run.** The task does not permit a mutated copy of the source, and the clone is read-only. By reading instead of by experiment: no test sends `x-vercel-isr`, so deleting the new `else if` branch would leave the suite green (that is the merge-base code, which passes the same tests); flipping it to `!== '1'` would be caught by "ignores untrusted x_astro_path query param on _render". The missing case is named in finding 2.
- Not checked: behaviour on Vercel itself (header stripping, direct reachability of `/_isr`, the ISR cache), lint and type-check (the rest of the monorepo is not installed), and the full adapter suite.

### Dead code

None introduced. The `ASTRO_PATH_PARAM` import removed by #15959 is used again.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements
- [ ] Edge cases handled — header presence on revalidation requests is unverified (finding 3)
- [x] Error paths handled
- [ ] Tests cover the change adequately — no test reaches the new branch (finding 2)

#### Readability
- [ ] Names are clear and consistent — bare `'x-vercel-isr'` literal (finding 3)
- [x] Logic is straightforward
- [x] No unnecessary complexity

#### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it (not a refactor)
- [ ] No feature logic in shared modules; file stays within a healthy size — ISR-only override is active in the shared `_render` entry (finding 1); file size is fine

#### Security
- [x] No secrets in code
- [ ] Input validated at boundaries — `x_astro_path` is applied unvalidated (finding 1)
- [x] No injection vulnerabilities
- [ ] Auth checks in place — the override is gated on a non-secret header (finding 1)
- [ ] External data sources treated as untrusted — request header and query are trusted (finding 1)

#### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

#### Verification
- [x] Tests pass — the two focused suites, 4/4
- [ ] Build succeeds — not rebuilt here; the existing build of the head was used
- [x] Manual verification done (if applicable) — by the author on Vercel, and in-process here

#### Verdict
- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

**Merge recommendation: do not merge as is.** Address finding 1 (restrict and validate the ISR override, or show that Vercel guarantees both that clients cannot set `x-vercel-isr` and that `/_isr` cannot be requested directly) and finding 2 (handler-level tests). The remaining comments are optional.
