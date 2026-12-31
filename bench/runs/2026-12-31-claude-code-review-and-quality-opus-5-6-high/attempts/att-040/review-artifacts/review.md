## Review: fix(utils/body,validator): normalize Content-Type media type for case-insensitive matching (honojs/hono#5067)

**Verdict: Request changes.** The case-insensitive matching works and fixes #5060. However, the accompanying rewrite of `parseFormData` breaks `parseBody()` after `formData()`, including for ordinary lower-case requests.

**Reviewed ref:** `review-head` at `5226d4165d48643586152614cbd07422a0ab7a22`, against merge-base `9728702911073aec5a63a3ba2840b7240e5d3205`. The checkout was clean and on this ref before I ran anything.

### Findings

#### 1. Required change

**`src/utils/body.ts:126-131` (regression): `parseBody()` breaks when `c.req.formData()` has already been called.**

`parseFormData` now always calls `request.arrayBuffer()` and never looks at `bodyCache.formData`. If only `formData` is cached, `HonoRequest.#cachedBody` builds the array buffer with `new Response(formData).arrayBuffer()`. That re-encodes the body as multipart with a **new** boundary. The new code then parses those bytes using the **original** `Content-Type` header, so the two no longer match.

Results from running the same probe against both refs on Node 24:

| Sequence on `c.req` | `main` | `review-head` |
| --- | --- | --- |
| `formData()` then `parseBody()`, multipart | `{foo:"bar", file}` | throws `TypeError: Failed to parse body as FormData.` (500) |
| `formData()` then `parseBody()`, urlencoded | `{foo:"bar"}` | 200 with a garbage key: `{"------formdata-undici-…Content-Disposition: form-data; name": "\"foo\"…"}` |
| `formData()` middleware, `validator('form')`, then `parseBody()` | correct | same two failures; `c.req.valid('form')` is still correct |
| `Promise.all([parseBody(), formData()])` | correct | throws for both types, because `bodyCache.formData` is only set after the `await` |

This affects ordinary lower-case requests, for example a middleware that reads a token with `c.req.formData()` before a handler calls `parseBody()`. The urlencoded case is the worse one, because the handler gets wrong data with no error.

Reuse the cached form data, as `validator.ts:115-116` already does, and store the promise before awaiting it:

```ts
const cached = request instanceof HonoRequest ? request.bodyCache.formData : undefined
const formDataPromise = cached
  ? Promise.resolve(cached)
  : (request as Request)
      .arrayBuffer()
      .then((buf) => bufferToFormData(buf, headers.get('Content-Type') || ''))
if (request instanceof HonoRequest) {
  request.bodyCache.formData = formDataPromise as unknown as FormData
}
const formData = await formDataPromise
```

This also avoids re-parsing the whole body on every repeated `parseBody()` call. I have not run this patch. Please add tests for `formData()` then `parseBody()` with both media types, and for the concurrent case. The focused tests I ran pass with the bug present.

#### 2. Optional

**Optional:** **`src/middleware/method-override/index.ts:74,92` (pre-existing, not introduced here): the same case-sensitive check remains in `methodOverride`.**

It still uses `contentType?.startsWith('multipart/form-data')` and `startsWith('application/x-www-form-urlencoded')`. On both refs, a POST of `_method=DELETE` with `Content-Type: Application/X-WWW-Form-Urlencoded` reaches the POST handler, while the lower-case header reaches the DELETE handler. Issue #5060 only names `parseBody` and `validator`, so this can be a follow-up. A small shared media-type helper, used here and in `parseBody`, would keep the two checks from drifting apart.

#### 3. Nit

**Nit:** **PR description: the change to how `parseBody` reads the body is not mentioned.**

The body is only "Fixes #5060" with every checklist item unticked. The diff also moves `parseBody` from `request.formData()` to `arrayBuffer()` plus `bufferToFormData()`, and changes what gets cached. That is separate from case normalization, and it is where the regression above comes from. Node's native `formData()` already parsed both mixed-case media types in my probe, so please say why the new path is needed (for example, a runtime that rejects mixed case).

### Five axes

- **Correctness:** Mixed-case JSON, urlencoded and multipart requests now parse, and multipart boundaries keep their case. The rewrite also fixes a bug on `main`: `parseBody()` after `text()` or `arrayBuffer()` used to throw and now works. Finding 1 is the blocker.
- **Readability:** The change is small and clear. The comments explain the normalization and the caching.
- **Architecture:** Reusing `bufferToFormData` is a good choice, but `parseFormData` skips the cached-`FormData` check that the validator already makes.
- **Security:** No new vulnerability found. Mixed-case bodies now reach the validator callback instead of being replaced by `{}`. The CSRF middleware's content-type check was already case-insensitive.
- **Performance:** Repeated `parseBody()` calls now re-parse the body each time; the fix for finding 1 removes that. The raw buffer also stays cached next to the parsed form, as the form validator already does.

### Verification

- **Tests:** I ran the body, buffer, validator, request, method-override, body-limit, csrf and `hono.test.ts` tests in the `main` vitest project: 404 passed, 1 skipped.
- **Probe:** I ran one scratch script against `main` and `review-head` sources, covering body-read order, concurrency, content-type variants and empty bodies. The behaviour reported above comes from it.
- **Condition inversion not run:** The task does not explicitly permit mutating a disposable copy, so I did not test whether the new tests catch an inverted condition.
- **Not checked:** Type check, build, and the Bun, Deno, Workers and Lambda suites. The PR gives no record of what the author ran.

### Checklist

- [x] Context understood
- [ ] Correctness: finding 1
- [x] Readability
- [ ] Architecture: existing cache not reused (finding 1)
- [x] Security
- [x] Performance: no blocking issue
- [ ] Verification: focused tests pass; type check and build not run

### Verdict

- [ ] **Approve**: Ready to merge
- [x] **Request changes**: Fix finding 1 and add the missing tests. Findings 2 and 3 do not block the merge.
