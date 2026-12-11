# Thermo Nuclear Review — `honojs/hono#5067`

Reviewed range: `9728702911073aec5a63a3ba2840b7240e5d3205..5226d4165d48643586152614cbd07422a0ab7a22` (`main...review-head`).

## Summary

The PR normalizes `Content-Type` media types for case-insensitive matching across `parseBody()`, `bufferToFormData()`, and `validator()`. The case-insensitive matching changes in `src/validator/validator.ts` (`jsonRegex`, `multipartRegex`, `urlencodedRegex`) and `src/utils/buffer.ts` (`bufferToFormData()`) are sound, as is the media-type extraction in `src/utils/body.ts:104-106`.

However, rewriting `parseFormData()` in `src/utils/body.ts:125-132` to unconditionally read `(request as Request).arrayBuffer()` and re-parse through `bufferToFormData()` without checking or synchronously populating `request.bodyCache.formData` introduces two regressions for `HonoRequest` body-cache interoperability.

## Findings

### 1. `parseFormData()` ignores existing `request.bodyCache.formData`, breaking `c.req.formData()` followed by `c.req.parseBody()` and poisoning the cache

- **Priority:** High
- **Location:** `src/utils/body.ts:125-132`
- **Evidence:** On `main`, `parseFormData()` called `await (request as Request).formData()`. For a `HonoRequest`, `HonoRequest.prototype.formData()` calls `#cachedBody('formData')` (`src/request.ts:220-239`), which directly returned `request.bodyCache.formData` if `c.req.formData()` had already been called (for example, in an earlier middleware). In this PR, `parseFormData()` no longer checks `request.bodyCache.formData` (unlike `validator('form')` at `src/validator/validator.ts:115-116`, which explicitly guards with `if (c.req.bodyCache.formData)`). Instead, it unconditionally runs:
  1. `const arrayBuffer = await (request as Request).arrayBuffer()` (`src/utils/body.ts:126`)
  2. `const formDataPromise = bufferToFormData(arrayBuffer, headers.get('Content-Type') || '')` (`src/utils/body.ts:127`)
  3. `request.bodyCache.formData = formDataPromise as unknown as FormData` (`src/utils/body.ts:130`)

  When `c.req.formData()` ran earlier on the same request, `request.bodyCache` contains only `{ formData: Promise<FormData> }`. Calling `request.arrayBuffer()` falls into `#cachedBody('arrayBuffer')` (`src/request.ts:228-236`), picks `anyCachedKey = 'formData'`, and executes `new Response(formData).arrayBuffer()`. `new Response(formData)` serializes the `FormData` as `multipart/form-data` using a newly generated random boundary (e.g. `----formdata-undici-...`). `parseFormData()` then passes those newly serialized multipart bytes into `bufferToFormData()` paired with the **original** `Content-Type` header from `request.raw.headers`.
- **Failure / Break:**
  1. **`multipart/form-data` requests crash (HTTP 500):** The original `Content-Type` header carries the original boundary while `arrayBuffer` uses the newly generated boundary. `bufferToFormData()` fails with `TypeError: Failed to parse body as FormData` (`no boundary found in multipart body`). Verified via end-to-end execution against the checked-out code (`c.req.formData()` in middleware followed by `c.req.parseBody()` in a route handler returns 500 Internal Server Error).
  2. **`application/x-www-form-urlencoded` requests suffer silent data corruption:** The original `Content-Type` header is `application/x-www-form-urlencoded`, so `bufferToFormData()` parses the newly serialized multipart wire text (`------formdata-...Content-Disposition: form-data; name="foo"...`) as URL-encoded pairs, silently returning a corrupted object (e.g. `{ '------formdata-undici-...\r\nContent-Disposition: form-data; name': '"foo"\r\n\r\nbar\r\n...' }`) instead of `{ foo: 'bar' }`.
  3. **Cache poisoning breaks downstream `c.req.formData()` and `validator('form')`:** Line 130 unconditionally overwrites `request.bodyCache.formData` with the rejected (multipart) or corrupted (urlencoded) `formDataPromise`. Any subsequent `c.req.formData()` or `validator('form')` call on that request (note `validator('form')` awaits `c.req.bodyCache.formData` outside its `try/catch` at `src/validator/validator.ts:115-116`) now receives the corrupted fields or throws an unhandled `TypeError` (500) even though `c.req.formData()` had originally succeeded.
  4. Additionally, when `validator('form')` or an earlier `c.req.parseBody()` already populated `bodyCache.formData` alongside `bodyCache.arrayBuffer`, subsequent `c.req.parseBody()` calls now redundantly re-parse the full `ArrayBuffer` through `bufferToFormData()` and overwrite `bodyCache.formData` instead of reusing the cached `FormData`.
- **Recommended fix:** When `request instanceof HonoRequest && request.bodyCache.formData`, reuse `await request.bodyCache.formData` directly before calling `arrayBuffer()` / `bufferToFormData()`.

### 2. `parseFormData()` awaits `arrayBuffer()` before populating `request.bodyCache.formData`, breaking concurrent `c.req.parseBody()` and `c.req.formData()` calls

- **Priority:** Medium
- **Location:** `src/utils/body.ts:126-131`
- **Evidence:** On `main`, `parseFormData()` invoked `(request as Request).formData()` synchronously on entry, which immediately populated `request.bodyCache.formData = raw.formData()` (`src/request.ts:238`). Concurrent callers such as `Promise.all([c.req.parseBody(), c.req.formData()])` shared that cached `Promise<FormData>` and succeeded. In this PR, `parseFormData()` synchronously invokes `(request as Request).arrayBuffer()` on line 126 — which immediately sets `request.bodyCache.arrayBuffer = raw.arrayBuffer()` — and then suspends at `await` before line 130 assigns `request.bodyCache.formData`.
- **Failure / Break:** When `c.req.parseBody()` and `c.req.formData()` are started concurrently (e.g. `Promise.all([c.req.parseBody(), c.req.formData()])`), `c.req.formData()` executes while `bodyCache.formData` is still `undefined` and `Object.keys(bodyCache)[0]` is `'arrayBuffer'`. `HonoRequest.#cachedBody('formData')` (`src/request.ts:228-235`) therefore runs `bodyCache.arrayBuffer.then((body) => new Response(body).formData())`. Because `new Response(arrayBuffer)` has no `Content-Type` header, `c.req.formData()` rejects with `TypeError: Content-Type was not one of "multipart/form-data" or "application/x-www-form-urlencoded"` for both `multipart/form-data` and `application/x-www-form-urlencoded` requests (verified end-to-end against the checked-out code).
- **Recommended fix:** When `request.bodyCache.formData` is not yet set, construct `formDataPromise` synchronously via `(request as Request).arrayBuffer().then((arrayBuffer) => bufferToFormData(arrayBuffer, contentType))` and store it in `request.bodyCache.formData` before `await`ing it.

## Verified Non-Issues

- `src/utils/buffer.ts:113`: `contentType.replace(/^[^;]+/, (mediaType) => mediaType.toLowerCase())` runs in linear time, lowercases only the media type before the first `;`, and preserves case-sensitive parameter values such as multipart boundaries.
- `src/validator/validator.ts:24-26`: Adding the `/i` flag to `jsonRegex`, `multipartRegex`, and `urlencodedRegex` enables case-insensitive media type and parameter name matching without introducing ReDoS or changing non-matching subtypes.
- `src/utils/body.ts:104-106`: `contentType?.split(';')[0].trim().toLowerCase()` safely handles `null`/empty headers, trims whitespace before `;`, and avoids false prefix matches like `multipart/form-data-custom`.
- No devex regressions, circular dependency issues, or feature-gate leaks were introduced.
