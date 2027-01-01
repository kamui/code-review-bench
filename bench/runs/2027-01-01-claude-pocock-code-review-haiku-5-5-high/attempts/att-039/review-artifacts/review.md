## Standards

## Standards review: `main...review-head` (71ae51338)

Scope: `.changeset/common-cats-travel.md` and `packages/integrations/vercel/src/serverless/entrypoint.ts`. Line numbers are post-change (review-head). I read the diff, AGENTS.md, CONTRIBUTING.md, the PR template, and `biome.jsonc` at the merge-base. I did not run Biome or the tests.

**Hard violations: none found.** A changeset is present (CONTRIBUTING requires one), it names the correct package (`@astrojs/vercel`), and it uses a `patch` bump for a fix. The PR body is not in the checkout, so the PR template's Testing and Docs sections cannot be checked.

### `packages/integrations/vercel/src/serverless/entrypoint.ts`

**1. Line 21: `let realPath = undefined;`**
- Axis: Standards. Severity: judgement call.
- Cited: AGENTS.md, "follow the same conventions and patterns that you detect in the surrounding code."
- Hunk: `+		let realPath = undefined;`
- The merge-base used `null` for "no path" (`: null;` on the original line 20), and both `headers.get` and `searchParams.get` return `null` when absent. The new `undefined` sentinel is inconsistent with that. Initialising with `null` would match.

**2. Lines 24: `} else if(request.headers.get('x-vercel-isr') === '1') {`**
- Axis: Standards. Severity: judgement call, weak.
- Smell: Primitive Obsession (magic literal).
- Hunk: `+		} else if(request.headers.get('x-vercel-isr') === '1') {`
- The Astro headers on lines 19, 40 and 23 are exported constants from `../index.js`, so a constant would fit that pattern. Line 55 already inlines a Vercel-owned header (`'x-deployment-id'`), which weakens this point, so I report it with low confidence.

**3. Lines 22–26: ISR branch has no rationale comment**
- Axis: Standards. Severity: judgement call.
- Smell: Mysterious Name (the reason for the branch is not stated where it is used).
- Hunk: `+		} else if(request.headers.get('x-vercel-isr') === '1') {` followed by `+			realPath = url.searchParams.get(ASTRO_PATH_PARAM);`
- The reason is that ISR requests do not carry `ASTRO_PATH_HEADER` and must take the path from the query string. That rationale is documented only in `index.ts` (the `ISR_PATH` comment). The neighbouring code in this file comments Vercel-specific behaviour (line 53), so a short comment here would follow local practice.

**Checked, no finding:**
- Duplicated Code, Repeated Switches, Data Clumps, Feature Envy, Message Chains, Middle Man, Refused Bequest, Speculative Generality, Divergent Change, Shotgun Surgery: none in the diff. The two branches each assign `realPath` once and are not a repeated shape.
- The new import of `ASTRO_PATH_PARAM` is alphabetically placed.

**Skipped (tooling-enforced):** `if(` without a space on lines 22 and 24, and the missing semicolon on line 23. `biome.jsonc` sets the formatter to tab indentation with `semicolons: "always"`, and AGENTS.md says Biome enforces formatting.

### `.changeset/common-cats-travel.md`

**4. Line 5: `Fix vercel ISR path rewrite`**
- Axis: Standards. Severity: judgement call, nit.
- Cited: none documented. The convention is from the existing `.changeset/` entries, which mostly read "Fixes …" and name the user-visible symptom. The changeset docs are external and not in the checkout.
- Hunk: `+Fix vercel ISR path rewrite`
- It describes the internal rewrite rather than what users saw (404s), so a reader of the changelog learns nothing about the impact.

### PR body (not in the checkout)

**5. No regression test in the diff**
- Axis: Standards. Severity: judgement call, unverifiable here.
- Cited: PR template, "If no tests added, explain why." CONTRIBUTING, "Write a test and run it. This is useful if you're making a specific fix."
- The diff adds no test. The PR body is not in the checkout, so I cannot tell whether its Testing section explains the omission. If it does not, this becomes a hard breach of the template.

**Out of axis, not counted, for routing to a security review:** the ISR branch trusts any request carrying `x-vercel-isr: 1` and takes the rendered path from `x_astro_path` in the query string. Unlike the middleware-secret branch, nothing gates it. I did not check whether Vercel strips a client-supplied `x-vercel-isr` header, and I could not verify that offline.

**Findings: 5 total (0 hard, 5 judgement calls).**

## Spec

# Spec review: vercel ISR path fix (`main...review-head`, head `71ae51338`)

**(a) Requirements missing or partial:** None. The spec asks for ISR pages to stop returning 404 by changing the request path for ISR requests. The diff does this: when `x-vercel-isr` is `1`, it takes the path from `x_astro_path` and rewrites `url.pathname`. The spec's other points are a PR description, not product requirements: "No additional test cases added" and "No docs needed". The changeset is a normal Astro patch note, so its absence or presence is not a spec gap.

**(b) Scope creep:** None. Every change in `entrypoint.ts` is on the ISR path-selection logic. The `let realPath = undefined` restructuring only reshapes the existing header read.

**(c) Implemented but looks wrong:**

1. **File:** `packages/integrations/vercel/src/serverless/entrypoint.ts` · **Line:** 24 (the `else if` check, with the path read on line 25) · **Axis:** Spec · **Category:** c
   - **Spec line quoted:** "we need to change the request path when serving an ISR path"
   - **Explanation:** The new fallback trusts the `x-vercel-isr: 1` request header and the `x_astro_path` query parameter without checking the middleware secret, which the existing path header requires. Any client that can send `x-vercel-isr: 1` can make the function route and render an arbitrary path. I could not confirm offline whether Vercel strips that header from external requests, so this depends on that behaviour.

**Count of findings: 1** (one category (c) item; categories (a) and (b) are empty.)

---

**Summary:** Standards: 5 findings (0 hard, 5 judgement calls); worst within Standards: #1 (`let realPath = undefined;` uses a sentinel inconsistent with the `null` convention). Spec: 1 finding (c.1, ISR branch trusts `x-vercel-isr` without the middleware secret); worst within Spec: that finding.
