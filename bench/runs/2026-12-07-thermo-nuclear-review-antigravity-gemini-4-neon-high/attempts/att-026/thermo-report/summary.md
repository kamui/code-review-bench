# Thermo Nuclear Review — `honojs/hono#5067`

Scope reviewed: `main...review-head` (`9728702911073aec5a63a3ba2840b7240e5d3205..5226d4165d48643586152614cbd07422a0ab7a22`), covering `src/utils/body.ts`, `src/utils/body.test.ts`, `src/utils/buffer.ts`, `src/utils/buffer.test.ts`, `src/validator/validator.ts`, and `src/validator/validator.test.ts`.

## Findings

### 1. `parseFormData()` ignores and overwrites a cached `bodyCache.formData`, breaking `c.req.formData()` followed by `c.req.parseBody()`

- **Priority:** High
- **Location:** `src/utils/body.ts:125-132`
- **Evidence:**
  Before this PR, `parseFormData()` called `await (request as Request).formData()`, which went through `HonoRequest.#cachedBody('formData')` (`src/request.ts:220-239`) and reused `request.bodyCache.formData` directly when already populated. In the new implementation (`src/utils/body.ts:125-132`), `parseFormData()` never checks `request.bodyCache.formData` (unlike `validator('form')` at `src/validator/validator.ts:115-116`); instead, it unconditionally calls `await (request as Request).arrayBuffer()`, passes the bytes to `bufferToFormData(arrayBuffer, headers.get('Content-Type') || '')`, and unconditionally overwrites `request.bodyCache.formData = formDataPromise as unknown as FormData` on line 130.

  When `c.req.formData()` has already been called before `c.req.parseBody()` (for example in an earlier middleware, in `c.req.formData()` -> `validator('form')` -> `c.req.parseBody()`, or via `Promise.all([c.req.formData(), c.req.parseBody()])`), `request.bodyCache` contains only `formData` (`bodyCache.arrayBuffer` is unset). Calling `(request as Request).arrayBuffer()` hits `HonoRequest.#cachedBody('arrayBuffer')` (`src/request.ts:228-235`), which falls back to `anyCachedKey = 'formData'` and runs `new Response(formData).arrayBuffer()`. `new Response(formData)` always serializes `FormData` as `multipart/form-data` with a newly generated random boundary, regardless of the original request's `Content-Type` header. `parseFormData()` then passes those re-serialized bytes to `bufferToFormData()` paired with the *original* `Content-Type` header and overwrites `request.bodyCache.formData` with the resulting `formDataPromise`.

  Verified dynamically against the checkout (both sequential `formData() -> parseBody()` and `formData() -> validator('form') -> parseBody()`, as well as concurrent `Promise.all([formData(), parseBody()])`, all of which succeed on `main`):
  - `multipart/form-data`: `bufferToFormData()` looks for the original boundary in bytes delimited by the newly generated boundary and throws `TypeError: Failed to parse body as FormData.` (`no boundary found in multipart body`).
  - `application/x-www-form-urlencoded`: `bufferToFormData()` parses the re-serialized multipart envelope as URL-encoded parameters and silently returns corrupted data such as `{'------formdata-undici-...\\r\\nContent-Disposition: form-data; name': '"foo"\\r\\n\\r\\nbar\\r\\n------formdata-undici-...--\\r\\n'}` instead of `{ foo: 'bar' }`.
- **Failure / Impact:**
  1. **Runtime crash (HTTP 500)** on any `multipart/form-data` route where `c.req.formData()` runs before `c.req.parseBody()` (even with an intervening `validator('form')`, since `validator` reuses `bodyCache.formData` without populating `bodyCache.arrayBuffer`).
  2. **Silent data corruption** on any `application/x-www-form-urlencoded` route where `c.req.formData()` runs before `c.req.parseBody()`, returning malformed multipart-header garbage as form keys and values.
  3. **Cache poisoning**: because line 130 overwrites `request.bodyCache.formData` with the failing/corrupted `formDataPromise`, any subsequent `c.req.formData()` or `validator('form')` call on the same request also rejects (multipart) or returns corrupted fields (`formData.get('foo') === null` for urlencoded).
- **Remediation:** Check `if (request instanceof HonoRequest && request.bodyCache.formData)` first and reuse `await request.bodyCache.formData` instead of re-reading `arrayBuffer()` and overwriting the cache.

### 2. `parseFormData()` caches `bodyCache.formData` only after `await request.arrayBuffer()`, breaking concurrent `c.req.parseBody()` and `c.req.formData()` calls

- **Priority:** Medium
- **Location:** `src/utils/body.ts:126-131`
- **Evidence:**
  In `parseFormData()` (`src/utils/body.ts:126-131`), line 126 synchronously calls `(request as Request).arrayBuffer()`, which invokes `HonoRequest.#cachedBody('arrayBuffer')` (`src/request.ts:238`) and immediately sets `request.bodyCache.arrayBuffer = raw.arrayBuffer()`, then suspends at `await` *before* line 130 populates `request.bodyCache.formData`.

  If `c.req.formData()` is called before `arrayBuffer()` settles — for example `Promise.all([c.req.parseBody(), c.req.formData()])` — `HonoRequest.#cachedBody('formData')` (`src/request.ts:222-236`) sees `bodyCache.formData === undefined` and falls back to `anyCachedKey = 'arrayBuffer'`, executing `(bodyCache.arrayBuffer).then((body) => new Response(body).formData())`. Because `new Response(arrayBuffer)` has no `Content-Type` header, `response.formData()` rejects with `TypeError: Content-Type was not one of "multipart/form-data" or "application/x-www-form-urlencoded".`.

  Verified dynamically against the checkout for both `multipart/form-data` and `application/x-www-form-urlencoded` (both standard and mixed-case). On `main`, `parseFormData()` synchronously called `(request as Request).formData()`, which immediately populated `request.bodyCache.formData = raw.formData()` before yielding, so `Promise.all([c.req.parseBody(), c.req.formData()])` shared the same cached promise and succeeded.
- **Failure / Impact:** Concurrent `c.req.parseBody()` and `c.req.formData()` calls (such as `Promise.all([c.req.parseBody(), c.req.formData()])`) now reject with `TypeError: Content-Type was not one of "multipart/form-data" or "application/x-www-form-urlencoded".` on both `multipart/form-data` and `application/x-www-form-urlencoded` requests, regressing behavior that previously worked on `main`.
- **Remediation:** When `request.bodyCache.formData` is not yet populated, construct the chained promise synchronously before awaiting (e.g. `const formDataPromise = (request as Request).arrayBuffer().then((arrayBuffer) => bufferToFormData(arrayBuffer, headers.get('Content-Type') || ''))`) and store it in `request.bodyCache.formData` immediately prior to `await formDataPromise`.

## Other Reviewed Changes

- `src/utils/body.ts:104-106`: Extracting `contentType?.split(';')[0].trim().toLowerCase()` and comparing against `'multipart/form-data'` / `'application/x-www-form-urlencoded'` handles mixed-case media types and optional whitespace before `;`, and avoids prefix false positives such as `multipart/form-data-extra`.
- `src/utils/buffer.ts:113`: `contentType.replace(/^[^;]+/, (mediaType) => mediaType.toLowerCase())` lowercases only the media type before `;` in linear time without altering case-sensitive parameter values such as multipart boundaries.
- `src/validator/validator.ts:24-26`: Adding the `/i` flag to `jsonRegex`, `multipartRegex`, and `urlencodedRegex` enables case-insensitive media type matching without introducing ReDoS or changing parameter preservation.
- `src/utils/body.test.ts`, `src/utils/buffer.test.ts`, `src/validator/validator.test.ts`: Added tests cover mixed-case media types and replace the brittle `vi.spyOn(req, 'formData')` mock with real `FormData` entries. Focused vitest execution passed (4 files, 144 passed, 1 pre-existing skipped).
