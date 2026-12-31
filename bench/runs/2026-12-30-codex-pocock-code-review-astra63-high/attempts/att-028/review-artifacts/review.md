## Standards

No documented standard violations found. All three findings are judgment calls.

- **Possible Feature Envy, with a correctness regression** — `src/utils/body.ts:125–132` writes `request.bodyCache.formData = formDataPromise as unknown as FormData` without checking the cache. After `await c.req.formData()`, `c.req.parseBody()` reserializes the cached form with a new multipart boundary through `src/request.ts:228–235`, then parses those bytes with the original boundary. Reuse the cached form before reading bytes and test both call orders.

- **Possible Duplicated Code** — `src/utils/body.ts:125–127` repeats `request instanceof HonoRequest ? request.raw.headers : request.headers` and `headers.get('Content-Type')` from lines 101–102. Pass the original header from `parseBody` to `parseFormData`.

- **Possible Duplicated Code** — `src/utils/body.test.ts:60–66` and `src/validator/validator.test.ts:312–322` both use `.replace('multipart/form-data', 'Multipart/Form-Data')` and `await source.arrayBuffer()` to preserve the generated boundary. A shared multipart fixture could keep both tests aligned. The adjacent case variants in `src/utils/body.test.ts:45–54`, `src/utils/buffer.test.ts:120–132`, and `src/validator/validator.test.ts:149–159,293–307` could also use table-driven tests.

## Spec

The mixed-case guards and suggested tests from issue #5060 are present. Separate Node checks reproduced both regressions below with lowercase multipart and URL-encoded requests. The four focused Vitest suites had 144 passing tests and one skipped.

- **High · `src/utils/body.ts:126–130`** — “Parameter values such as multipart boundaries should remain intact.” After `await c.req.formData()`, `parseBody()` reserializes the cached `FormData` via `new Response(body)` in `src/request.ts:228–235`. This generates a fresh multipart boundary, but the parser uses the original header. Multipart parsing fails, and URL-encoded forms lose their fields because the parser receives multipart bytes. Reuse cached form data before reading bytes.

- **Medium · `src/utils/body.ts:126–130`** — “Supported media type matching should be case-insensitive for the media type portion.” The change also alters when Hono caches the form. In `Promise.all([c.req.parseBody(), c.req.formData()])`, the second call sees only the cached array buffer. It reconstructs a response without `Content-Type` and rejects. Register the form promise before the first `await` to preserve concurrent reads.

**Summary** — Standards has 3 findings, the most serious being direct cache handling that breaks multipart rereads. Spec has 2 findings, the most serious being failed or incorrect parsing after `formData()` (high).
