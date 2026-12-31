# Review: `main...review-head` (`5226d416`, honojs/hono#5067)

## Standards

No hard violations of a documented standard. There are four judgement calls: one tied to the PR template and three baseline smells. The four relevant test files (`body`, `buffer`, `validator`, `request`) pass: 144 passed, 1 skipped. ESLint, Prettier and `tsc` were not run, since tooling enforces those.

### Documented standards

#### 1. New body-cache behaviour has no direct test, and one ordering is broken

- **Location:** `src/utils/body.ts:125-132`
- **Type:** judgement call. The standard is `.github/pull_request_template.md`, "Add tests", which is qualified by "if applicable".
- **What changed:** `parseFormData` used to call `request.formData()`. It now calls `arrayBuffer()`, re-parses the result, and writes `request.bodyCache.formData`. Every test the diff adds covers mixed-case headers.
- **Existing coverage:** the `/cached` validator test covers `parseBody()` followed by the form validator. Nothing covers either of these:
  - `parseBody()` followed by `c.req.formData()`, which is what the new comment promises.
  - `c.req.formData()` followed by `parseBody()`.
- **Why it matters:** the second ordering is a regression. With only `formData` cached, `#cachedBody('arrayBuffer')` (`src/request.ts:228-235`) re-serializes it through `new Response(formData)`, which generates a **new** boundary. `bufferToFormData` then parses those bytes using the **original** header. Multipart throws `Failed to parse body as FormData.`; urlencoded silently returns one garbage key made of multipart text. The old code returned the cached `FormData`.
- **Fix:** use `request.bodyCache.formData` when it is present, as `src/validator/validator.ts:115` already does. Add tests for both orderings, multipart and urlencoded.

### Baseline smells (all judgement calls)

#### 2. Possible Duplicated Code / Feature Envy: "buffer → FormData → cache" exists twice and differs

- **Location:** `src/utils/body.ts:126-131` and `src/validator/validator.ts:115-121`

  ```ts
  // body.ts
  const formDataPromise = bufferToFormData(arrayBuffer, headers.get('Content-Type') || '')
  request.bodyCache.formData = formDataPromise as unknown as FormData
  // validator.ts (existing)
  formData = await bufferToFormData(arrayBuffer, contentType)
  c.req.bodyCache.formData = formData
  ```

- **Why it matters:** both sites manage `HonoRequest`'s cache from outside the class. One checks the cache first and the other doesn't, which causes finding 1. One stores a promise and the other a resolved value, and the `as unknown as FormData` cast hides that mismatch from the type checker.
- **Fix:** share one helper that checks the cache, parses, and stores, and call it from both places. Typing `BodyCache` to allow promises would remove the double cast.

#### 3. Possible Duplicated Code / Shotgun Surgery: the case-insensitivity rule is written three ways, and one form-parsing site is missed

- **Location:** `src/utils/body.ts:104`, `src/utils/buffer.ts:113`, `src/validator/validator.ts:24-26`

  ```ts
  contentType?.split(';')[0].trim().toLowerCase()
  contentType.replace(/^[^;]+/, (mediaType) => mediaType.toLowerCase())
  /^multipart\/form-data(...)?$/i
  ```

- **Why it matters:** each site needs its own fix, so sites get missed. `src/middleware/method-override/index.ts:74,92` still uses case-sensitive `startsWith` for the same two media types. A mixed-case form request now parses in `parseBody` but skips method override. That file is outside the diff, so this may be a follow-up.
- **Fix:** add a small media-type helper in `src/utils`, use it in `body.ts` and `buffer.ts`, and adopt it in `method-override`. The validator regexes also check parameters, so `/i` is reasonable there.

#### 4. Possible Duplicated Code: header lookup repeated in caller and callee (minor)

- **Location:** `src/utils/body.ts:101-102` and `src/utils/body.ts:125,127`

  ```ts
  const headers = request instanceof HonoRequest ? request.raw.headers : request.headers
  ```

- **Why it matters:** `parseBody` has already resolved `contentType`, and it is the only caller of `parseFormData`. The `|| ''` fallback can never be reached, because `parseFormData` only runs when the media type matched.
- **Fix:** pass `contentType` into `parseFormData`, then drop the second lookup and the fallback. Update the function's JSDoc `@param` list to match.

## Spec

Spec source: issue honojs/hono#5060. The requested case-insensitive matching is there and works. However, the change also rewrites how `parseBody()` reads the body. The issue didn't ask for that, and it breaks lower-case requests that work on `main`.

### (a) Missing or partial requirements

None. All three suggested tests are present: `parseBody()` urlencoded, `validator('json')`, and `validator('form')` urlencoded plus multipart. The case-sensitive multipart boundary is preserved.

### (b) Behaviour not asked for

#### 1. `parseBody()` fails or returns garbage after `c.req.formData()`

- **Location:** `src/utils/body.ts:125-132`, mainly line 126
- **Severity:** high (regression)
- **Spec:** "Normalize or parse the media type portion before matching" and "Parameter values such as multipart boundaries should remain intact." Nothing asks for a different body-reading path.
- **Cause:** `main` called `request.formData()`, which reuses `bodyCache.formData`. Head always calls `request.arrayBuffer()`. If only `formData` is cached, `HonoRequest.#cachedBody` runs `new Response(formData).arrayBuffer()`, which re-serializes the form as multipart with a **new** boundary. Head then parses those bytes using the **original** `Content-Type`. Separately, `bodyCache.formData` is only set after an `await`, so a concurrent `c.req.formData()` misses it.
- **Evidence:** one probe bundled against both versions and run on Node 24.21, with ordinary lower-case content types and a single field `message=hello`:

  | Sequence | main | head |
  |---|---|---|
  | multipart: `formData()` then `parseBody()` | 200 `{"message":"hello"}` | **500** `TypeError: Failed to parse body as FormData.` |
  | urlencoded: `formData()` then `parseBody()` | 200 `{"message":"hello"}` | **200 with garbage**: `{"------formdata-undici-…Content-Disposition: form-data; name":"\"message\"…"}` |
  | `formData()` in middleware, then `validator('form')`, then `parseBody()` | correct | multipart 500; urlencoded: `valid('form')` correct, `parseBody()` garbage |
  | `Promise.all([parseBody(), formData()])` | correct | **500** for both types (`Content-Type was not one of…`) |
  | `Promise.all([formData(), parseBody()])` | correct | multipart 500, urlencoded garbage |

- **Why it matters:** middleware that reads `c.req.formData()` before a handler calls `parseBody()` is a plausible setup. The urlencoded case silently corrupts data. The existing tests don't cover any of these sequences; the three changed test files pass (106 passed, 1 skipped).
- **Fix:** keep the new guard at lines 104-106 and restore `const formData = await (request as Request).formData()` in `parseFormData`, dropping the `bufferToFormData` import and the cache write. In a scratch copy, every row above then returns correct results, and mixed-case urlencoded and multipart `parseBody()` still work because Node's own parser accepts mixed case. Bun, Deno and workerd were not checked. If another runtime does need the buffered path, use `bodyCache.formData` when it exists, and set it synchronously before any `await`. Either way, add regression tests for `formData()` then `parseBody()`, and for the concurrent case.
- **Side effects of the rewrite:** `text()` then `parseBody()` now works (500 on `main`), and `parseBody()` then `text()` now returns the original bytes instead of a re-encoded form. Both are improvements, but unrequested, and the suggested fix reverts them. They would fit better in a separate change.

#### 2. An existing test was rewritten to fit the new read path

- **Location:** `src/utils/body.test.ts:84-92`
- **Severity:** low (follows from 1)
- **Spec:** "Normalize or parse the media type portion before matching". Nothing asks for a different body-reading path.
- **Why it matters:** the `dot: true` test dropped its `vi.spyOn(req, 'formData')` mock because `parseBody()` no longer calls `formData()`. The new version is fine as a test, but it shows that the change goes beyond matching. It should still suit the fix suggested in finding 1, though it wasn't run that way.

### (c) Implemented but wrong

Nothing beyond finding 1. The `i` flags in `src/validator/validator.ts:24-26` are correct: `Application/JSON` and `APPLICATION/VND.API+JSON; Charset=UTF-8` both validate on head and gave `{}` on `main`. `bufferToFormData` in `src/utils/buffer.ts:113` lower-cases only the part before `;`.

### Optional follow-up (outside the issue's code path)

`src/middleware/method-override/index.ts:74` and `:92` still use case-sensitive `startsWith()` on the same media types, so mixed-case forms skip the method override. The issue names only `parseBody()` and `validator()`, so this is not a gap in this PR.

## Summary

**Standards:** 4 findings, all judgement calls; worst is the untested body-cache rewrite in `parseFormData`, where the `formData()` then `parseBody()` order is broken. **Spec:** 2 findings plus 1 optional follow-up; worst is the unrequested read-path change that makes `parseBody()` fail or return garbage after `c.req.formData()`.
