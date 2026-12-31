# Code review: `main...review-head` (withastro/astro#16079)

One commit: `71ae51338 fix(vercel): Fix ISR path rewrite to prevent 404`. The spec is the pull-request title and body, because there is no linked issue.

## Standards

No hard violations beyond what tooling already covers.

1. **No regression test for the ISR path override** (`packages/integrations/vercel/src/serverless/entrypoint.ts:21-26`)
   - **Status:** judgement call. The rule is documented, but as advice.
   - **Rule:** `CONTRIBUTING.md:530`, "Always test business logic". Also `.github/PULL_REQUEST_TEMPLATE.md:12`, "If no tests added, explain why." The PR body says "No additional test cases added" and describes manual testing, but gives no reason.
   - **Why it matters:** This branch decides which requests may override the path. #15959 changed the same logic and broke ISR without a test failing. `test/isr.test.js` only checks generated config and never calls the function. `test/path-override-security.test.js` covers untrusted overrides, but not with `x-vercel-isr` set.
   - **Fix:** That security test already has a `loadFunctionModule` helper that calls `.fetch(new Request(...))`. Reuse it to assert that `/_isr?x_astro_path=/one` with `x-vercel-isr: 1` renders `/one`. Also add a case that pins the intended `_render` behaviour when a request carries that header.

2. **Possible Primitive Obsession** (`packages/integrations/vercel/src/serverless/entrypoint.ts:24`)
   - **Status:** judgement call (baseline smell).
   - **Hunk:** `} else if(request.headers.get('x-vercel-isr') === '1') {`
   - **Why it matters:** The other headers used for path and locals trust in this file are named constants from `../index.js` (`ASTRO_PATH_HEADER`, `ASTRO_MIDDLEWARE_SECRET_HEADER`). This one is a bare string with no comment on why it is trusted. The only nearby explanation of the ISR rewrite is at `src/index.ts:60-62`.
   - **Fix:** Add a named constant such as `VERCEL_ISR_HEADER`. Add a short comment saying that ISR functions don't receive the original path, and why the header is trusted.

**Checked, not findings**

- **Formatting:** the `if(` spacing (lines 22 and 24) and missing semicolon (line 23) are left to the repo's formatter.
- **Changeset:** present, with the correct package and a `patch` bump, as `CONTRIBUTING.md:232` requires.
- **`STYLE_GUIDE.md`:** adds no TypeScript rules beyond the automated ones.

## Spec

The main requirement is met. The built `_isr` handler, called with `/_isr?x_astro_path=/one` and `x-vercel-isr: 1`, returns 200 "One". Without the header it returns 404, which reproduces the reported bug. However, the gate that restores ISR also reopens much of what #15959 closed.

1. **The ISR gate is a request header that `_render` also honours** (`packages/integrations/vercel/src/serverless/entrypoint.ts:24-26`)
   - **Category:** (c) looks implemented, but the implementation looks wrong. Most serious on this axis.
   - **Spec:** "we need to change the request path **when serving an ISR path**."
   - **Problem:** The gate is a plain request header, not proof that the ISR function is running. `_render` shares this entrypoint, so it honours the header even when ISR isn't configured.
   - **Executed:** On the non-ISR fixture's `_render`, `/api/public?x_astro_path=/api/private` with `x-vercel-isr: 1` returns `{"id":"private"}`. Without the header it returns `public`. `/nope/x?x_astro_path=/api/private` with the header also returns `private`.
   - **Why it matters:** This undoes #15959's stated guarantee that override values are "only applied when the trusted middleware secret is present". Path-based firewall or edge-middleware checks could be bypassed.
   - **Not verified:** whether Vercel strips a client-sent `x-vercel-isr`. Nothing in the repo shows that it does.
   - **Fix:** Make the decision from something the client can't set, such as a build-time marker present only in the `_isr` function. Add a `_render` test with the spoofed header.

2. **`_isr` accepts any path, including ones in `isr.exclude`** (`packages/integrations/vercel/src/serverless/entrypoint.ts:24-25`)
   - **Category:** (c) looks implemented, but the implementation looks wrong.
   - **Spec:** "we need to change the request path **when serving an ISR path**."
   - **Executed:** `/_isr?x_astro_path=/two` with the header returns 200 "Two", although `/two` is excluded in that fixture.
   - **Why it matters:** When edge middleware is enabled, `index.ts` sends excluded routes through it, but `_isr` skips it. If `/_isr` is publicly reachable, no spoofed header may be needed, and the response could be cached. This part is inferred. The behaviour predates #15959, which had closed it.
   - **Fix:** Reject override paths that match excluded routes.

3. **ISR requests with a body throw when the request is rebuilt** (`packages/integrations/vercel/src/serverless/entrypoint.ts:27-33`)
   - **Category:** (a) partial. Lower severity, older code.
   - **Spec:** "**any route** served by ISR result in a 404."
   - **Problem:** A POST with a body to `/_isr?x_astro_path=/one` with the header throws `RequestInit: duplex option is required when sending a body` (executed). The rebuild code is unchanged, but the new branch makes ISR requests reach it again.
   - **Not verified:** whether Vercel sends the header on POSTs.
   - **Fix:** Pass `duplex: 'half'` when there is a body.

**Scope and limits**

- **Scope creep (b):** none.
- **Tests:** the 4 existing tests in `path-override-security` and `isr` pass, but none covers the new branch.
- **Not verifiable offline:** that Vercel sends `x-vercel-isr: 1` on every ISR invocation, including revalidation. The whole fix depends on this, and the only evidence is the author's manual test.

## Summary

Standards: 2 findings, both judgement calls; the worst is the missing regression test for the ISR path override. Spec: 3 findings; the worst is that `_render` also honours the `x-vercel-isr` header, which reopens the path override #15959 closed.
