## Review: fix(utils/body,validator): normalize Content-Type media type for case-insensitive matching (honojs/hono#5067)

**Verdict: Request changes.** The mixed-case fix works, but the rewritten form parsing breaks `parseBody()` after `formData()`. For urlencoded forms it returns corrupt data without an error.

**Reviewed ref:** `review-head` at `5226d4165d48643586152614cbd07422a0ab7a22`, against merge-base `9728702911073aec5a63a3ba2840b7240e5d3205`. The checkout was clean before and after testing.

### Findings

#### 1

**Critical:** `src/utils/body.ts:125-132` — `c.req.parseBody()` breaks when `c.req.formData()` has already been called (regression).

`parseFormData` used to call `request.formData()`, which returned the cached `FormData`. It now always calls `request.arrayBuffer()`. When only `formData` is cached, `HonoRequest.#cachedBody` (`src/request.ts:220-239`) builds the buffer with `new Response(formData).arrayBuffer()`. That re-encodes the body as multipart with a **new** boundary, and line 127 then parses it using the **original** `Content-Type`.

Results on Node 24 with ordinary lower-case content types, base compared with head:

| Sequence | `main` | `review-head` |
| --- | --- | --- |
| multipart: `formData()` then `parseBody()` | `{"message":"hello"}` | throws `TypeError: Failed to parse body as FormData.` (500) |
| urlencoded: `formData()` then `parseBody()` | `{"message":"hello","b":"2"}` | **no error, corrupt data**: `{"------formdata-undici-…\r\nContent-Disposition: form-data; name": "\"message\"…"}` |
| either: `formData()`, then `validator('form')`, then `parseBody()` | correct | same failures as above |
| either: `Promise.all([formData(), parseBody()])` | correct | same failures as above |
| either: `Promise.all([parseBody(), formData()])` | correct | throws `TypeError: Content-Type was not one of…` (500) |

A middleware that reads a field with `c.req.formData()` before a handler calls `c.req.parseBody()` is enough to trigger this. No existing test covers that order, so the suite stays green.

**Suggested fix:** Reuse `bodyCache.formData` when it is present, and set it before the first `await` so concurrent readers share it. Pass `contentType` in from `parseBody`, which already has it:

```ts
const bodyCache = request instanceof HonoRequest ? request.bodyCache : undefined
let formDataPromise = bodyCache?.formData as Promise<FormData> | FormData | undefined
if (!formDataPromise) {
  formDataPromise = (request as Request)
    .arrayBuffer()
    .then((arrayBuffer) => bufferToFormData(arrayBuffer, contentType))
  if (bodyCache) {
    bodyCache.formData = formDataPromise as unknown as FormData
  }
}
const formData = await formDataPromise
```

I ran this version in a scratch copy, and every sequence above returned the correct body, as did the mixed-case inputs. Please also add tests for `formData()` then `parseBody()`, for both multipart and urlencoded, and for the two concurrent orders.

#### 2

**Consider:** (pre-existing, not a regression) `src/middleware/method-override/index.ts:74,92` — `methodOverride` has the same case-sensitivity bug.

These checks still use a case-sensitive `startsWith()`. A form POST with `Application/X-WWW-Form-Urlencoded` and `_method=DELETE` is routed to the `POST` handler, while the lower-case version reaches `DELETE`. Base and head behave the same, so this change did not cause it. It is the same bug as #5060 in a place the issue does not list.

**Suggested fix:** Match on the normalized media type here too, either in this PR or in a follow-up issue. A small shared helper would also replace the inline normalization in `body.ts:104`.

#### 3

**Optional:** PR description — explain why the body-reading path changed.

The PR body is only `Fixes #5060` and an unticked checklist. The diff also changes how every form body is read (`formData()` becomes `arrayBuffer()` plus `bufferToFormData()`), and that is where the regression above comes from. On Node 24, native `Request.formData()` already accepts `Multipart/Form-Data`, so the reason for the rewrite is not evident from the code.

**Suggested fix:** Say in the description which runtime needs the rewrite, and list the tests that were run. If no supported runtime needs it, keep `request.formData()` and change only the guard, which also removes the regression.

### Five axes

- **Correctness:** All the cases in #5060 now work: mixed-case urlencoded and multipart in `parseBody()`, and mixed-case JSON and form types in `validator()`. Multipart boundaries keep their case. Finding 1 is the blocker. As a side benefit, `text()` or `arrayBuffer()` followed by `parseBody()` threw on `main` and now works.
- **Readability:** The guard in `parseBody` is clearer than the old `startsWith()` pair, and the comments explain intent.
- **Architecture:** Reusing `bufferToFormData` matches what the validator does. The gap is that `parseFormData` skips the `bodyCache.formData` check that the validator makes at `validator.ts:115`.
- **Security:** No new vulnerability found. Mixed-case JSON and form requests now reach validators with their real data instead of `{}`. The CSRF content-type check was already case-insensitive.
- **Performance:** No blocking concern. For a `HonoRequest`, the raw buffer now stays cached alongside the parsed `FormData`, as the validator path already did.

The change is small (+107 / −18) and adds no dependencies or dead code.

### Verification

- **Tests:** 404 passed and 1 skipped across 8 files: body, buffer, validator, request, hono, and the method-override, csrf and body-limit middleware.
- **Base/head comparison:** I ran the same scratch probe against `main`, `review-head` and the suggested fix, using Node 24.
- **Condition inversion experiment:** Not performed. The task does not explicitly permit mutation testing in a disposable copy. The missing `formData()` then `parseBody()` coverage comes from the probe and from reading the tests.
- **Not run:** type check, lint, build, the full test suite, and the Deno, Bun, Workers and Lambda suites. The failures above are confirmed on Node only.
- **Author's verification:** None recorded; the PR checklist is unticked.

### Merge recommendation

- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Fix finding 1 and add its regression tests before merging. Findings 2 and 3 are optional.
