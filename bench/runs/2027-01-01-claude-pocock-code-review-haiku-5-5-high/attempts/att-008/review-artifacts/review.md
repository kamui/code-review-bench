# Code review: `main...review-head` (honojs/hono#5067)

Fixed point: `main` (merge-base `9728702911073aec5a63a3ba2840b7240e5d3205`). Head: `review-head` (`5226d4165d48643586152614cbd07422a0ab7a22`).
Commits: `5226d416 fix(utils/body,validator): normalize Content-Type media type for case-insensitive matching`.
Spec source: originating issue honojs/hono#5060 (included in the packet).

## Standards

1. **`src/utils/buffer.ts` L106 (`bufferToFormData`). Severity: hard. Standard: PR template, "Add TSDoc/JSDoc to document the code".**
   Quote: `export const bufferToFormData = (` with the new media-type normalization at L112–113.
   Why: the function has no doc block, and the change adds behavior (case-insensitive media type, boundary preserved) that a maintainer needs documented. The gap predates the diff, but the diff edits this function and leaves it undocumented.
   Fix: add a TSDoc block stating that the media type is lowercased and parameters such as `boundary` are kept as-is.

2. **`src/utils/body.ts` L104 and `src/utils/buffer.ts` L113. Severity: judgement. Smell: Duplicated Code.**
   Quotes: `const mediaType = contentType?.split(';')[0].trim().toLowerCase()` and `contentType.replace(/^[^;]+/, (mediaType) => mediaType.toLowerCase())`.
   Why: the same concept, "lowercase the media type and keep parameters", is implemented two different ways in one change. The media-type literals are also repeated.
   Fix: export one helper (for example `normalizeContentType` in `buffer.ts`) and call it from both sites.

3. **`src/utils/body.ts` L125 and L127 (inside `parseFormData`). Severity: judgement. Smell: Duplicated Code / Data Clumps.**
   Quote: `const headers = request instanceof HonoRequest ? request.raw.headers : request.headers` and `headers.get('Content-Type') || ''`.
   Why: `parseBody` (L101–102) already computes the same `headers` and `contentType`. `parseFormData` recomputes both, so the `request` and `contentType` pair travels together across the two functions.
   Fix: pass the already-read `contentType` into `parseFormData`.

4. **`src/utils/body.ts` L128–131 (cache write in `parseFormData`). Severity: judgement. Smell: Feature Envy.**
   Quote: `request.bodyCache.formData = formDataPromise as unknown as FormData`.
   Why: `parseFormData` reaches into `HonoRequest`'s `bodyCache` to plant a value. That cache is owned by `HonoRequest`, so the write belongs on the request. Its JSDoc (L113–120) also does not mention the caching side effect. Separately, `formDataPromise as unknown as FormData` hides that the cache holds a `Promise` while `Body.formData` is typed `FormData` (`src/request.ts` L25). That is a type-safety point for the correctness axis, not a standards breach.
   Fix: add a method on `HonoRequest` (for example `cacheFormData(p)`) and call it here. Document the side effect in the JSDoc.

5. **`src/middleware/method-override/index.ts` L74 and L92. Severity: judgement. Smell: Shotgun Surgery (incomplete change). Outside the diff, cited for context.**
   Quotes: `if (contentType?.startsWith('multipart/form-data'))` and `if (contentType?.startsWith('application/x-www-form-urlencoded'))`.
   Why: the commit aims at case-insensitive form-type matching, but this sibling check, which uses the same concept, is still case-sensitive. The change touched `body.ts` and `validator.ts` and left this one behind.
   Fix: route these checks through the same normalization helper from finding 2, or decide explicitly that this middleware is out of scope.

6. **`src/utils/body.test.ts` L61–63 and `src/validator/validator.test.ts` L313–315. Severity: judgement. Smell: Duplicated Code.**
   Quote: `source.headers.get('Content-Type')!.replace('multipart/form-data', 'Multipart/Form-Data')`.
   Why: the same three-line construction of a mixed-case multipart header appears in both test files.
   Fix: move it into a small shared test helper.

**Standards count: 6 findings (1 hard, 5 judgement). Worst Standards issue: finding 1 (missing TSDoc on `bufferToFormData`).**

## Spec

Spec: honojs/hono#5060 (issue body, verbatim in the packet). The PR body is only "Fixes #5060" with an unchecked author checklist.

1. **(b) Scope creep: `parseFormData` rewritten, and a test rewritten to match it.**
   File: `src/utils/body.ts`, line 126.
   Spec line: "Supported media type matching should be case-insensitive for the media type portion. Parameter values such as multipart boundaries should remain intact."
   Why it matters: the spec's premise is that the platform `Request` already parses these media types. The reviewer checked with Node: `new Request(...).formData()` parses both `Application/X-WWW-Form-Urlencoded` and `Multipart/Form-Data; boundary=…`. So the change from `request.formData()` to `arrayBuffer()` plus `bufferToFormData()` (with a manual `bodyCache.formData` write, lines 126–131) is not needed to meet the spec. It also forced the "should not update file object properties" test to drop its `vi.spyOn(req, 'formData')` mock and build a real `FormData` instead (`src/utils/body.test.ts`, line 89). That test was rewritten to fit the new code, not left as it was.
   Suggested fix: restore `const formData = await (request as Request).formData()` in `parseFormData`. Keep only the guard change at lines 104–106. Restore the original mock in `body.test.ts` around lines 88–92.

2. **(c) Regression: `parseBody()` breaks when the form body was already read through `c.req`.**
   File: `src/utils/body.ts`, line 126 (`request.arrayBuffer()` on a `HonoRequest`).
   Spec line: "`parseBody()` handles `Application/X-WWW-Form-Urlencoded`."
   Why it matters: on a `HonoRequest`, `arrayBuffer()` goes through `#cachedBody` (`src/request.ts`, lines 220–239). If `bodyCache.formData` is already set, that method takes the "any cached key" branch and calls `.then` on it:
   - `validator('form')` stores a `FormData` object, not a promise (`src/validator/validator.ts`, line 121). Then `c.req.parseBody()` calls `.then` on a `FormData`, which throws a TypeError. Before this change it returned the cached data.
   - If `c.req.formData()` or an earlier `parseBody()` has set a promise, the cached form is re-encoded with a new boundary. Parsing it against the original `Content-Type` boundary then fails.
   Before this change, `request.formData()` returned the cached value in both cases. The reviewer reasoned this from the code and did not run it.
   Suggested fix: the same as finding 1. Reverting to `request.formData()` removes the regression. If the arrayBuffer path is kept, check `bodyCache.formData` first and handle both a `FormData` object and a promise.

3. **(a) Partial: the "preserve multipart boundary" requirement is only covered at the buffer level.**
   File: `src/validator/validator.test.ts`, line 309.
   Spec line: "`validator('form')` handles mixed-case urlencoded/multipart media types while preserving multipart boundary behavior."
   Why it matters: the validator test uses the undici-generated boundary, which is already lowercase. A regression that lowercased the boundary would not fail it. The only mixed-case boundary check is in `src/utils/buffer.test.ts`, line 120, which tests `bufferToFormData` directly.
   Suggested fix: add a validator-level test with a mixed-case boundary, such as `Multipart/Form-Data; boundary=sampleBoundary`.

Checked and fine: the `/i` flags in `validator.ts` (lines 24–26) do not lowercase boundary values, because the boundary character class already includes both cases. `bufferToFormData` (`src/utils/buffer.ts`, line 113) lowercases only the media type, using `^[^;]+`.

**Spec count: 3 findings (1 category b, 1 category c, 1 category a). Worst Spec issue: finding 2 (regression in `parseBody()` after `c.req` caching).**

## Summary

- Standards: 6 findings (1 hard, 5 judgement). Worst within Standards: finding 1.
- Spec: 3 findings (1 scope creep, 1 regression, 1 partial test coverage). Worst within Spec: finding 2.

No cross-axis ranking is applied.
