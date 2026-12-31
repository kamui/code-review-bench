## Standards

No documented-standard violations found. All three findings are judgment calls.

- **Possible Duplicated Code** — `src/utils/body.ts:125` repeats `const headers = request instanceof HonoRequest ? request.raw.headers : request.headers` from line 101. The parser reads the header again after matching the media type. Pass the `contentType` already read by `parseBody` into `parseFormData` so both steps use the same value.

- **Possible Duplicated Code** — `src/utils/body.ts:126–130` repeats the validator’s `await ...arrayBuffer()` → `bufferToFormData(...)` → `bodyCache.formData = ...` sequence at `src/validator/validator.ts:115–121`. The parser stores `formDataPromise as unknown as FormData` while the validator stores the resolved value. Centralize conversion and caching in the request implementation so both paths use one cache contract.

- **Possible Duplicated Code** — `src/utils/body.test.ts:61` and `src/validator/validator.test.ts:313` both use `source.headers.get('Content-Type')!.replace('multipart/form-data', 'Multipart/Form-Data')` with `await source.arrayBuffer()`. Both tests need to keep the generated boundary paired with the serialized body. `src/utils/buffer.test.ts:120` also repeats the adjacent multipart fixture and assertion with different capitalization. Share a fixture that returns the body and matching header, and parameterize the buffer test by media type.

## Spec

The requested mixed-case examples are covered, including a multipart boundary with mixed capitalization. The focused Vitest run across the body, buffer, validator, and request suites had 144 passes and one skip.

- **P2 — Concurrent form reads can reject** — `src/utils/body.ts:126–130`. Issue #5060 asks for “Supported media type matching should be case-insensitive for the media type portion.” The change also affects ordinary lowercase forms. In `Promise.all([c.req.parseBody(), c.req.formData()])`, `parseBody()` caches the array buffer and suspends before caching `formData`. The second call goes through `new Response(body).formData()` without a Content-Type and rejects. Previously both calls shared the same form-data promise. Reuse an existing form-data promise or cache the normalized parsing promise before the first `await`.

**Summary** — Standards: 3 findings, worst is duplicated form conversion with inconsistent cache values. Spec: 1 finding, worst is concurrent form reads rejecting (P2).
