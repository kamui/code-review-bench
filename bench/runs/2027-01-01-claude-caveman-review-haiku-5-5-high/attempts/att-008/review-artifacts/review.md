src/utils/body.ts:L126-130: 🔴 bug: parseFormData now reads via `arrayBuffer()`, bypassing `bodyCache.formData`. If `c.req.formData()` or `validator('form')` ran first, `#cachedBody('arrayBuffer')` re-serializes the cached FormData with a new multipart boundary, but `bufferToFormData` uses the original request boundary. Urlencoded returns junk keys (`{"------formdata-undici-…": …}`); multipart throws `Failed to parse body as FormData`. Reproduced on Node: base returns `{foo:'bar'}`, head does not. Fix: if `request.bodyCache.formData` is set, await it and skip re-parsing; take the `arrayBuffer` path only when uncached. Add a `formData()`-then-`parseBody()` test.

src/middleware/method-override/index.ts:L74: 🟡 risk: same case-sensitive `startsWith` left at L74 and L92. `Multipart/Form-Data` POST skips `_method` override. Fix: reuse the normalized media-type check from `body.ts`, or note as follow-up.

src/middleware/pretty-json/index.ts:L51: 🔵 nit: `startsWith('application/json')` still case-sensitive. Response header is usually app-set lowercase, so low impact. Fix: normalize if touching this.

src/utils/body.ts:L130: 🔵 nit: `as unknown as FormData` hides a type mismatch. `BodyCache` types values as resolved, but this stores a Promise (as other keys do). Fix: type `BodyCache` values as Promises and drop the cast.

src/utils/buffer.ts:L113: 🔵 nit: lowercasing media type here looks redundant for multipart. Raw `Response.formData()` accepted `Multipart/Form-Data; boundary=x` on Node (urlencoded not checked). Fix: drop the rewrite if urlencoded also passes; keep tests.
