## Standards

No documented standards violations found. These three findings are judgment calls.

- **Possible Duplicated Code** — `src/utils/body.ts:125` repeats `const headers = request instanceof HonoRequest ? request.raw.headers : request.headers` from line 101. Pass the `contentType` already read by `parseBody()` into `parseFormData()` to avoid the second lookup and the `|| ''` fallback.

- **Possible Feature Envy / Duplicated Code** — `src/utils/body.ts:126–130` adds `const formDataPromise = bufferToFormData(arrayBuffer, headers.get('Content-Type') || '')` and `request.bodyCache.formData = formDataPromise as unknown as FormData`. This repeats the validator’s read, decode, and cache sequence at `src/validator/validator.ts:115–121`. A second `parseBody()` reparses the buffer and overwrites the cached form. Put normalized parsing and cache reuse in `HonoRequest.formData()`.

- **Possible Duplicated Code** — `src/utils/body.test.ts:61` and `src/validator/validator.test.ts:313` both use `source.headers.get('Content-Type')!.replace('multipart/form-data', 'Multipart/Form-Data')` and `await source.arrayBuffer()` to preserve a generated boundary. A shared test fixture could return the bytes and modified header.

## Spec

The patch covers all mixed-case examples requested in #5060, including a case-sensitive multipart boundary. The focused Vitest run across the body, buffer, validator, and request suites passed 144 tests with one skipped.

- **Multipart regression after `formData()`** — `src/utils/body.ts:126` bypasses the cached form when it calls `arrayBuffer()`. Issue #5060 says “Parameter values such as multipart boundaries should remain intact.” If middleware has already called `await c.req.formData()`, `src/request.ts:228–235` reserializes that form through `new Response(body)` with a fresh boundary. `parseBody()` then uses the original boundary to decode those bytes and can throw even for a valid lowercase request. Reuse `request.bodyCache.formData` before reading bytes. This also preserves edits to cached fields. Add a multipart regression test that calls `formData()` before `parseBody()`.

- **Scope change** — `src/utils/body.ts:106` now checks equality, so `application/x-www-form-urlencoded-extra` returns `{}` where the old prefix check attempted parsing. Issue #5060 suggests “Normalize or parse the media type portion before matching”. Exact matching fits that guidance, though it changes behavior for unsupported types that share a prefix.

**Standards** — 3 findings, most significant is duplicated form parsing and cache handling. **Spec** — 2 findings, most significant is multipart parsing failing after `formData()`.
