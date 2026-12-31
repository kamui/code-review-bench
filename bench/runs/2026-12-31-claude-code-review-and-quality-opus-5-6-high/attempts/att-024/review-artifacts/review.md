## Review: honojs/hono#5067, fix(utils/body,validator): normalize Content-Type media type for case-insensitive matching

**Verdict: Request changes.** The case-insensitive matching works, but the rewritten `parseFormData` breaks `c.req.parseBody()` after `c.req.formData()`. That order worked before this PR.

**Reviewed ref:** `review-head` at `5226d4165d48643586152614cbd07422a0ab7a22`, against merge-base `9728702911073aec5a63a3ba2840b7240e5d3205`. The checkout was clean before and after the tests and probes.

### Findings

#### 1

`src/utils/body.ts:126-131`: **Regression: `c.req.parseBody()` returns corrupted data or throws if `c.req.formData()` ran first.**

`parseFormData` now always goes through `request.arrayBuffer()`. If only `bodyCache.formData` is populated, `#cachedBody` (`src/request.ts:228-235`) rebuilds the bytes with `new Response(formData).arrayBuffer()`. That produces a multipart body with a new boundary. Line 127 then parses those bytes using the request's original `Content-Type`, which no longer describes them.

I ran the same probe on both refs, calling `await c.req.formData()` and then `await c.req.parseBody()`:

| Request body | Base `97287029` | Head `5226d416` |
|---|---|---|
| urlencoded `a=1&b=x+y` | `{"a":"1","b":"x y"}` | `{"------formdata-undici-…\r\nContent-Disposition: form-data; name":"\"a\"\r\n\r\n1…"}` with no error |
| multipart | `{"a":"1","f":File}` | `TypeError: Failed to parse body as FormData.` (500) |

The same failure occurs when middleware reads `c.req.formData()`, `validator('form')` follows, and the handler calls `parseBody()`. Line 130 also overwrites the good cache entry, so a later `c.req.formData()` is broken too: field `a` is missing for urlencoded, and the call rejects for multipart.

**Fix:** reuse the cached form data before touching the bytes, as `validator.ts:115-116` already does:

```ts
if (request instanceof HonoRequest && request.bodyCache.formData) {
  return convertFormDataToBodyData<T>(await request.bodyCache.formData, options)
}
```

This also avoids parsing the form again on a second `parseBody()` or after `validator('form')`. Please add `formData()` then `parseBody()` tests for both media types in `src/request.test.ts`. The 8 related test files I ran all pass with this bug present.

#### 2

**Consider:** `src/utils/body.ts:125-132`: **Is the switch from `formData()` to `arrayBuffer()` needed for this fix?**

The issue is in the guard, and lines 104-106 fix that. On Node 24.21.0 the platform's own `Request.formData()` already parses `Multipart/Form-Data; boundary=SampleB`, and the issue reports the same for urlencoded. The rewrite caused the regression above and has a memory cost: `bodyCache` now holds the raw bytes as well as the parsed `FormData` for the life of the request. With a 64 MiB upload, `parseBody()` left a 64 MiB `arrayBuffer` cached on head and none on base.

It does have benefits. `text()` then `parseBody()` and `parseBody()` then `cloneRawRequest()` both failed on base and work on head. If those, or a runtime that rejects mixed-case types, are the reason, please say so in the PR description and add tests for them. Otherwise, going back to `request.formData()` is the smaller change and also removes the regression.

#### 3

**Optional (pre-existing, not a regression):** `src/middleware/method-override/index.ts:74` and `:92`: **`methodOverride` has the same case-sensitive check that this PR fixes elsewhere.**

A POST with `Content-Type: Application/X-WWW-Form-Urlencoded` and body `_method=DELETE` reaches the `POST` handler on both base and head. The lower-case version reaches `DELETE`. Issue #5060 only names `parseBody` and `validator`, so this can be a follow-up. A small shared helper that returns the normalized media type would cover this file and `body.ts:104`.

#### 4

**Nit:** `src/utils/buffer.test.ts:120-132`: **On Node 24 this test does not depend on the normalization added at `buffer.ts:113`.**

`new Response(body, { headers: { 'Content-Type': 'Multipart/Form-Data; boundary=SampleB' } }).formData()` already succeeds there without any lower-casing, so the test should stay green if the `.replace()` is removed. If another runtime needs the `.replace()`, name it in the code comment. If none does, the `.replace()` can go.

#### 5

**FYI** `src/utils/body.ts:106`: **Exact matching also changes how malformed headers are handled.**

A duplicated header that is joined into `application/x-www-form-urlencoded, application/x-www-form-urlencoded` parsed to `{"a":"1"}` on base and now returns `{}`. A type that only shares the prefix, such as `application/x-www-form-urlencodedx`, used to throw and now returns `{}`. Exact matching is the better rule, and `validator('form')` already rejects the joined form, so no action is needed.

### Five axes

- **Correctness:** Mixed-case JSON, urlencoded and multipart requests are now handled as #5060 asks, and multipart boundaries keep their case. The first finding is the one blocker.
- **Readability:** The guard is clear. The cast on line 130 matches how `bodyCache` is already typed and used.
- **Architecture:** Reusing `bufferToFormData` is reasonable, but `parseFormData` skips the cached-`formData` check that the validator makes.
- **Security:** No new vulnerability found. The CSRF middleware's form content-type check was already case-insensitive (`src/middleware/csrf/index.ts:30`), so the wider matching does not open a gap there.
- **Performance:** Raw form bytes are now retained, and repeated `parseBody()` calls parse the form again.

### Verification

- **Tests:** I ran the body, buffer, validator, request, hono, method-override, body-limit and CSRF tests on the reviewed ref: 404 passed, 1 skipped. None of them covers `formData()` followed by `parseBody()`.
- **Probes:** I bundled the same scripts against base and head source and ran them on Node 24.21.0. All base/head comparisons above come from those runs. I did not run the suggested fix.
- **Condition inversion:** Not performed, because the task does not explicitly permit testing a modified copy. The nit about the buffer test is inferred from the platform probe, not from a mutation run.
- **Not run:** The type check, the build, and the Deno, Bun, Workers and Lambda suites.
- **Author's evidence:** The PR description only links the issue, and every checklist item is unchecked, although tests are included. It does not mention the change in how bodies are read.
- **Size and dependencies:** +107/−18 in 6 files, with no dependency changes and no dead code found.

### Recommendation

- [ ] **Approve**: Ready to merge
- [x] **Request changes**: Fix the `formData()` then `parseBody()` regression and add tests for it. The other items do not block the merge.
