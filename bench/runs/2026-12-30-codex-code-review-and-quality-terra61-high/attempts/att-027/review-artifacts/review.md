## Review: Normalize Content-Type media type matching

### Findings

**Required — Reuse cached form data before reading the buffer** ([src/utils/body.ts:125-127](src/utils/body.ts#L125-L127))

When middleware calls `c.req.formData()` before `c.req.parseBody()`, `arrayBuffer()` serializes the cached `FormData` as a new multipart body with a new boundary. This code then parses those bytes using the original content type and boundary: multipart requests fail, and URL-encoded requests produce incorrect fields. The previous implementation reused the cached form data. Check and reuse `bodyCache.formData` before converting the body, and add coverage for both form types in this call order.

**Required — Cache the form-data promise before yielding** ([src/utils/body.ts:126-130](src/utils/body.ts#L126-L130))

If `parseBody()` and `formData()` run concurrently, `parseBody()` first caches an array-buffer promise and yields at line 126. The concurrent `formData()` call sees that buffer cache and tries to parse a new `Response` without a content type, so it rejects. Previously `parseBody()` populated the form-data cache synchronously, allowing both calls to share the promise. Install a shared form-data promise before the first await, and add a concurrent-call regression test.

### Five-axis assessment

- **Correctness:** The case-insensitive matching addresses the reported cases, but the form-data cache regressions above affect existing call sequences. The new tests do not cover those sequences.
- **Readability and simplicity:** The matching changes are straightforward; the new form-data conversion must account for the request cache's existing behavior.
- **Architecture:** The change uses the existing buffer conversion helper; cache coordination needs correction.
- **Security:** No new security issue identified in the reviewed changes.
- **Performance:** No material performance issue identified.

### Verification

Reviewed clean ref `review-head` at `5226d4165d48643586152614cbd07422a0ab7a22`, against merge-base `9728702911073aec5a63a3ba2840b7240e5d3205`. The focused body, buffer, and validator tests passed: 106 passed, 1 skipped. The packet does not state which tests or build the author ran; a build and platform runtime suites were not run here. The required condition-inversion experiment was not performed because the task does not explicitly permit testing a disposable copy in the private work directory. No pre-existing issue is reported as a regression.

### Verdict

**Request changes** — Correct the form-data cache regressions and cover the affected call sequences before merging.
