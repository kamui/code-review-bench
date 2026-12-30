## Review: Hono #5067 — Case-insensitive Content-Type matching

### Context

Issue #5060 calls for mixed-case JSON and form media types to reach the existing parsers while preserving case-sensitive multipart boundaries. The change also replaces the native form reader in `parseBody()` for lowercase requests.

### Correctness

**[src/utils/body.ts:126–130](src/utils/body.ts#L126) — Reuse cached FormData before reading bytes.** When middleware calls `await c.req.formData()` first, `#cachedBody` in `src/request.ts:228–235` serializes that cached form through `new Response(formData)`. The resulting bytes have a fresh multipart boundary, while `bufferToFormData` receives the original header. I reproduced `TypeError: Failed to parse body as FormData` on a valid lowercase multipart request. URL-encoded requests in the same call order feed multipart bytes to the URL-encoded parser. The base reused the cached form. Await `request.bodyCache.formData` when present before calling `arrayBuffer()`, and add regression tests for both encodings that read `formData()` before `parseBody()` and assert the field values.

The new tests cover mixed-case JSON, URL-encoded forms and multipart bodies. The explicit `sampleBoundary` fixture checks that normalization preserves boundary case. The existing validator tests exercise `parseBody()` after validation, when the raw bytes are already cached.

### Readability & Simplicity

The anchored validator expressions make the case change easy to inspect. The double cast from `Promise<FormData>` to `FormData` obscures the cache’s runtime behavior when tracing the read order above.

### Architecture

The parser and validator share `bufferToFormData`. The validator already checks the form cache at `src/validator/validator.ts:115`. The change adds no dependencies or orphaned code.

### Security

The validator retains its anchored checks and malformed-body error handling. The buffer helper preserves parameter values byte for byte. I found no new security issue in the changed paths.

### Performance

**Consider:** [src/utils/body.ts:126–130](src/utils/body.ts#L126) — Keep the native `formData()` path for requests whose media type is already lowercase. Every `HonoRequest` upload now retains the full raw `ArrayBuffer` alongside the parsed form for the request lifetime. Repeated `parseBody()` calls also reparse those bytes. Limit the buffer fallback to media types that need normalization and reuse the cached form on subsequent calls.

### Verification

- Verified a clean `review-head` at `5226d4165d48643586152614cbd07422a0ab7a22` before and after review. The merge base was `9728702911073aec5a63a3ba2840b7240e5d3205`.
- The main Vitest project ran the body, buffer, validator and request suites with coverage disabled. **144 passed, 1 skipped** across four files.
- A scratch script bundled outside the checkout reproduced the multipart failure on Node 24.24.0 after `formData()` returned the expected field.
- The packet records no author verification. The build and platform suites were outside the execution allowance. I skipped condition inversion because the policy did not explicitly permit testing a disposable checkout copy.

### Verdict

**Request changes** — Restore cached form reuse before merge so valid requests survive middleware reading the form first.
