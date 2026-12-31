## Standards

No documented standards violations found. The three code smells below are judgment calls.

- **Possible Feature Envy and Duplicated Code** — `src/utils/body.ts:125–132` repeats `request instanceof HonoRequest ? request.raw.headers : request.headers` from line 101 and writes `request.bodyCache.formData = formDataPromise as unknown as FormData`. The parser now manages the cache separately from `src/validator/validator.ts:115–121`. The validator checks for an existing form before decoding, while the parser overwrites it. Centralize form decoding and cache reuse in `HonoRequest.formData()` or a shared helper that accepts the already-read content type.

- **Possible Duplicated Code** — `src/utils/body.test.ts:60–66` and `src/validator/validator.test.ts:312–322` both call `.replace('multipart/form-data', 'Multipart/Form-Data')` and replay `await source.arrayBuffer()`. Both tests depend on keeping the generated boundary paired with the serialized bytes. Use a shared multipart fixture that returns the header and body together.

- **Possible Duplicated Code** — `src/utils/body.test.ts:45–54`, `src/utils/buffer.test.ts:120–132`, and `src/validator/validator.test.ts:149–159, 293–307` repeat adjacent success cases with different casing, such as `'Application/X-WWW-Form-Urlencoded; charset=UTF-8'` and its lowercase counterpart at line 336. The repeated setup and assertions make it harder to see which inputs differ. Parameterize the cases within each suite so the inputs and shared expectations stay together.

## Spec

**`parseBody()` loses form data after `c.req.formData()`** — `src/utils/body.ts:126–130`. Issue #5060 says “Parameter values such as multipart boundaries should remain intact.” When middleware reads `c.req.formData()` first, the new `arrayBuffer()` call serializes the cached form through `new Response(body)` at `src/request.ts:228–235`. That creates multipart bytes with a new boundary, but `parseBody()` decodes them using the original `Content-Type`. I reproduced both failures with lowercase headers on Node.js. Multipart parsing threw `TypeError: Failed to parse body as FormData`, and URL-encoded parsing returned multipart framing as part of a field name instead of `{ message: 'hello' }`. Await and reuse `request.bodyCache.formData` when present before reading bytes. Add regression tests for both encodings that call `formData()` before `parseBody()` and assert the returned fields.

The mixed-case examples in issue #5060 are covered. Across the four focused Vitest suites, 144 tests passed and one was skipped. The failure above was reproduced separately.

**Summary** — Standards had 3 findings, with duplicated form-cache handling the most significant. Spec had 1 finding, the loss of form data after an earlier `formData()` call.
