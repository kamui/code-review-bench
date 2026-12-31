## Standards

No documented-standard violations found. Both findings are judgment calls.

- **Possible Duplicated Code** — `src/utils/body.ts:101–102, 125–127`. Both functions use `request instanceof HonoRequest ? request.raw.headers : request.headers` to read `Content-Type`. Pass the value `parseBody` already read into `parseFormData`.
- **Possible Duplicated Code** — `src/utils/body.test.ts:61–64` and `src/validator/validator.test.ts:313–318`. Both tests use `.get('Content-Type')!.replace('multipart/form-data', 'Multipart/Form-Data')` and `await source.arrayBuffer()` to keep the boundary paired with the body. A shared fixture could return the matching header and body.

## Spec

**P1 — Reuse cached form data before reading the body as bytes** — `src/utils/body.ts:126–130`. Issue #5060 says “Parameter values such as multipart boundaries should remain intact.” I reproduced a failure on a lowercase multipart request. After `await c.req.formData()` returned the submitted field, `await c.req.parseBody()` threw `Failed to parse body as FormData.` The request cache converts the stored `FormData` back to bytes through `new Response(body)`, which generates a fresh boundary. `bufferToFormData` then reads those bytes using the original boundary. Reuse `request.formData()` when `bodyCache.formData` exists and add a regression test for this call order.

The focused body, buffer, validator, and request suites had 144 passing tests and one skipped test. I verified the cached multipart failure separately.

**Summary** — Standards has 2 findings, with repeated header lookup the main concern. Spec has 1 finding, a P1 multipart parsing regression after `formData()`.
