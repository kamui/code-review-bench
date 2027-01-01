# Code review: `main...review-head` (71ae513388df, fix(vercel): Fix ISR path rewrite to prevent 404)

Fixed point: `main` (merge-base `b089b904f1ed578e9edaefd129bf9843120a808f`). Head: `71ae513388df11d7dad6b1e0077c402ad03d0d62`. Diff: 2 files, +12 / −1.
Spec source: no originating issue; the pull-request body is the only statement of intent, so it is used as the spec.
Standards sources: `AGENTS.md`, `CONTRIBUTING.md`, `.github/PULL_REQUEST_TEMPLATE.md` (read at the merge-base), plus the smell baseline.

## Standards

**Finding 1 (hard violation, conditional on `x-vercel-isr` being client-settable; Vercel ingress behaviour unverified).** `packages/integrations/vercel/src/serverless/entrypoint.ts`, line 24–25
> `} else if(request.headers.get('x-vercel-isr') === '1') {` / `realPath = url.searchParams.get(ASTRO_PATH_PARAM);`

- Standard: the repo's executable security policy in `packages/integrations/vercel/test/path-override-security.test.js`: "ignores untrusted x_astro_path query param on _render". The test has no ISR case, so the new branch leaves it green.
- Why it matters: before this change, the query-param path override was honoured only with a valid `ASTRO_MIDDLEWARE_SECRET_HEADER`. The new branch honours it on a single request header. If a client can send `x-vercel-isr: 1`, it can route any request to an arbitrary internal path, which is the case the security test exists to block.
- Suggested fix: confirm that Vercel strips or sets `x-vercel-isr` so clients cannot forge it. If it cannot be guaranteed, gate the ISR branch on the middleware secret, or pass the path through the existing secret-gated `ASTRO_PATH_HEADER`. Add an ISR case to `path-override-security.test.js`.

**Finding 2 (judgement call, nit).** `.changeset/common-cats-travel.md`, line 5
> `Fix vercel ISR path rewrite`

- Standard: `CONTRIBUTING.md` requires a changeset, which is present. Existing changesets in `.changeset/` describe the user-visible effect (for example "Fixes an issue where `client:only` components could have duplicate…"). The PR template asks for changes to be described concisely.
- Why it matters: the entry does not say what users saw, which was a 404 on ISR paths. The commit message does.
- Suggested fix: something like "Fixes a 404 on `@astrojs/vercel` ISR pages when the path was rewritten".

**Finding 3 (judgement call).** `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 21–26 (no test in the diff)
> `} else if(request.headers.get('x-vercel-isr') === '1') {`

- Standard: `CONTRIBUTING.md`, "Write a test and run it … if you're making a specific fix". `test/isr.test.js` and `test/path-override-security.test.js` are the natural homes. The PR template's Testing section must explain any missing tests; the PR body is outside this diff, so it could not be checked.
- Why it matters: a bug fix with no regression test, in code that controls path trust, is how finding 1 goes unnoticed.
- Suggested fix: add a test that sends `x-vercel-isr: 1` with `x_astro_path` and asserts the rewrite, and one that sends the same without the header and asserts it is ignored.

**Finding 4 (judgement call, nit).** `packages/integrations/vercel/src/serverless/entrypoint.ts`, lines 21–26
> `let realPath = undefined;`

- Standard: `AGENTS.md`: "follow the same conventions and patterns that you detect in the surrounding code." The original line was `const realPath = hasValidMiddlewareSecret ? … : null;`. The new code uses a mutable `let` with a redundant `= undefined` initialiser and an if / else-if chain. The skew-protection block at line 53 documents its platform header with a link to Vercel's docs. The new `x-vercel-isr` branch has no equivalent comment.
- Why it matters: it drifts from the file's own style and leaves a reviewer unable to tell where `x-vercel-isr` comes from or why it is trusted.
- Suggested fix: add a one-line comment linking the Vercel ISR docs (or explaining the trust model). Optionally restore a `const` ternary or helper function, and drop the `= undefined`.

**Finding 5 (baseline smells): none survive.** Duplicated Code, Feature Envy, Data Clumps, Repeated Switches, Shotgun Surgery, Speculative Generality, Middle Man, Message Chains and Refused Bequest were checked and no instance was found in the changed lines. Primitive Obsession on the inline `'x-vercel-isr'` string is suppressed: the same file already uses an inline Vercel header (`'x-deployment-id'`, line 55).

Skipped as tooling-enforced: the missing semicolon on line 23 and the `if(` spacing on lines 22 and 24 (`biome.jsonc` sets `semicolons: "always"`).

Standards total: **5 findings** (1 hard violation, conditional; 4 judgement calls).

## Spec

**(a) Requirements missing or partial**

1. **Partial, low confidence.** `packages/integrations/vercel/src/serverless/entrypoint.ts:25`
   - Spec quote: "Fix a bug which prevented pages from being served by ISR by the vercel adapter."
   - What the code does: `realPath = url.searchParams.get(ASTRO_PATH_PARAM)` decodes the query value. `+` becomes a space, and a raw `&` or `#` in the substituted `$0` truncates the value. An ISR page whose path contains one of these characters would still 404.
   - Why it matters: the fix covers ordinary paths but not every ISR page.
   - Suggested fix: extract the raw `x_astro_path` value from `url.search` without `URLSearchParams` decoding, or confirm what form Vercel substitutes for `$0` and document it. Not verifiable from the checkout.

**(b) Scope creep**

- None found. The only behavioural change is the new `else if` branch. The changeset and the `realPath` restructuring serve that branch.

**(c) Implemented, but the implementation looks wrong**

1. **Important.** `packages/integrations/vercel/src/serverless/entrypoint.ts:24-25`
   - Spec quote: "This PR (withastro/astro#15959) introduced a bug with the vercel adaptor which made any route served by ISR result in a 404." and "we need to change the request path when serving an ISR path."
   - What the code does: `else if (request.headers.get('x-vercel-isr') === '1') { realPath = url.searchParams.get(ASTRO_PATH_PARAM); }` honours `x_astro_path` without the middleware secret. The header is client-supplied, and nothing in the checkout shows Vercel strips it. This branch runs in the shared entrypoint used for both `_render` and `_isr`.
   - Why it matters: #15959 (commit `335a20416`, "Require trusted secret for path overrides") removed exactly this trust: it replaced `request.headers.get(ASTRO_PATH_HEADER) ?? url.searchParams.get(ASTRO_PATH_PARAM)` with a secret-gated check. `test/path-override-security.test.js:30-38` pins that for `_render`. Those tests send the query param with no `x-vercel-isr` header, so they still pass. A request to `/_render?x_astro_path=/api/private` with `x-vercel-isr: 1` would now render `/api/private`. Direct `/_isr` requests are also affected. The new branch reopens the path-override hole #15959 closed. The spec's manual e2e evidence cannot show that the header is unspoofable.
   - Suggested fix: do not gate the path override on a client-controllable header. Options:
     - Carry the trust through the ISR rewrite, for example by having the ISR route set the middleware secret, so the existing secret check still applies.
     - Or keep the header gate only after confirming on the platform that `x-vercel-isr` is overwritten or stripped on ingress.
     - Either way, add a test to `test/path-override-security.test.js` asserting that `x-vercel-isr: 1` plus `x_astro_path` on `_render` is ignored. This would fail against the current branch and would document the trust boundary.

2. **Low.** `packages/integrations/vercel/src/serverless/entrypoint.ts:28-33`
   - Spec quote: "we need to change the request path when serving an ISR path."
   - What the code does: `url.pathname` is replaced, but the `x_astro_path=…` query parameter is kept on the rebuilt `Request`. User code therefore sees the internal parameter in `Astro.url` and `request.url`. The same file's comment at lines 48–51 ("hide the secret from the rest of user code") shows the intent to hide internals, and this does not follow it.
   - Why it matters: internal routing state leaks into user-visible URLs, and a page that echoes `Astro.url` will show it.
   - Suggested fix: delete `ASTRO_PATH_PARAM` from `url.searchParams` before building the new `Request`.

Not run: node tests and platform behaviour. Findings come from reading the head sources, the #15959 diff, and the existing tests. Whether Vercel sets `x-vercel-isr: 1` on ISR invocations, and whether clients can send it, are platform facts that could not be verified here. The spec says no tests were added; the missing automated coverage is consistent with the spec and is folded into (c)1's suggested fix.

Spec total: **3 findings** (1 important, 2 low).

## Summary

- Standards: 5 findings (1 hard violation, conditional; 4 judgement calls). Worst within axis: Standards finding 1, the `x-vercel-isr` header gate on `x_astro_path`.
- Spec: 3 findings (1 important, 2 low). Worst within axis: Spec (c)1, the same header gate reopening the path-override hole closed by #15959.
