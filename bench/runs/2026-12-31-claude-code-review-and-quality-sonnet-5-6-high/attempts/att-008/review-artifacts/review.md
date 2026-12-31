## Review: fix(utils/body,validator): normalize Content-Type media type (honojs/hono#5067)

**Reviewed ref:** `review-head` @ `5226d4165d48643586152614cbd07422a0ab7a22`, against merge-base `9728702911073aec5a63a3ba2840b7240e5d3205`. The checkout was clean.

**Verdict: Request changes.** The mixed-case fix works, but rewriting how `parseBody()` reads the body breaks `parseBody()` after `c.req.formData()`. The PR is already merged, so this needs a follow-up fix, ideally before the next release.

### Findings

**Critical:** `src/utils/body.ts:126-131`: `parseBody()` after `c.req.formData()` is now broken (regression).

`parseFormData` always calls `request.arrayBuffer()` and never checks `bodyCache.formData`. When `formData()` ran first, `HonoRequest` rebuilds the bytes with `new Response(cachedFormData).arrayBuffer()`. Those bytes are multipart with a new boundary, but they are parsed using the original `Content-Type` header. Base and head compared with the same probe:

| Request body, after `await c.req.formData()` | `main` | `review-head` |
|---|---|---|
| multipart, `parseBody()` | `{"a":"1"}` | throws `TypeError: Failed to parse body as FormData` |
| urlencoded, `parseBody()` | `{"a":"1"}` | **no error, wrong data**: the multipart text is split into a garbage key and value |

Line 130 then overwrites the good cached `FormData` with the bad result, so a later `c.req.formData()` also fails (multipart) or returns the garbage (urlencoded). Any app where a middleware reads `formData()` and the handler calls `parseBody()` is affected. The mixed-case fix does not need this.

**Fix:** reuse the cache first, at the top of `parseFormData`:

```ts
const cached = request instanceof HonoRequest ? request.bodyCache.formData : undefined
if (cached) {
  return convertFormDataToBodyData<T>(await cached, options)
}
```

I applied this to a scratch copy. All the `formData()` then `parseBody()` cases returned `{"a":"1"}` again, and the other orderings in the probe were unchanged. Add a test for `formData()` followed by `parseBody()`, for both multipart and urlencoded; none of the tests I ran covers it. `validator.ts:115-121` already does "cached FormData, else `arrayBuffer` then `bufferToFormData` then cache". A single shared helper would stop the two copies drifting apart, which is how this check was lost.

**Consider:** `src/utils/body.ts:104-106`: moving from `startsWith` to an exact match drops comma-joined headers.

With `Content-Type: application/x-www-form-urlencoded, application/x-www-form-urlencoded` (a header sent or appended twice), `main` returns `{"a":"1"}` and this head returns `{}` with no error. Exact matching is otherwise a good tightening, since it no longer accepts `multipart/form-datafoo`. If duplicated headers from clients or proxies should keep working, handle that case explicitly and test it. If not, mention the change in the release notes.

**Optional:** `src/utils/body.ts:126`: `parseBody()` now keeps the raw upload in memory.

`request.arrayBuffer()` stores the whole body in `bodyCache`, where it stays for the life of the request next to the parsed `FormData`. `new Response(arrayBuffer)` in `bufferToFormData` also takes its own copy while parsing. Before, `formData()` kept no raw buffer. For large multipart uploads on memory-limited runtimes this raises peak memory noticeably (I read this from the code and did not measure it). `validator('form')` already behaves this way.

Node 24's `Response.formData()` accepts mixed-case media types without any help (checked). If the other supported runtimes do too (not checked), you could keep `request.formData()` here and change only the guard. That would also avoid the Critical issue above.

**Optional (pre-existing):** `src/middleware/method-override/index.ts:74` and `:92` still match the media type case-sensitively.

Both use `contentType?.startsWith(...)`, so a `Multipart/Form-Data` or `Application/X-WWW-Form-Urlencoded` request silently skips the method override. This PR does not introduce or worsen it, but it is the same bug as #5060 and could be fixed here or in a follow-up. (Read from the code; not probed.)

**Optional:** `src/utils/buffer.test.ts:120-132`: this test does not guard the `buffer.ts` change on Node.

A plain `Response.formData()` on Node 24 already parses `Multipart/Form-Data; boundary=…` and `Application/X-WWW-Form-Urlencoded`, so the test should still pass if the lowercasing at `src/utils/buffer.ts:113` were removed. If the normalization is there for a particular runtime, name it in the comment. Then either cover it in that runtime's suite or assert the header passed to `Response`.

**FYI:** `src/utils/body.ts:125-131`: other visible effects of no longer calling `request.formData()`.

- **Better:** `parseBody()` after `text()` or `arrayBuffer()` used to throw and now works. `cloneRawRequest()` after `parseBody()` also round-trips correctly now; on `main` it failed for multipart and returned garbage for urlencoded.
- **Different:** `c.req.blob()` after `parseBody()` now has an empty `type` (it was `multipart/form-data;boundary=…`).
- **Different:** code that stubs or overrides `req.formData()` is no longer called by `parseBody()`. That is why the `should not update file object properties` test had to be rewritten.

### Five axes

- **Correctness:** the goal of #5060 is met for `parseBody()` and `validator()`, with one Critical regression and one edge-case change.
- **Readability:** the change is small and clear.
- **Architecture:** `body.ts` now repeats the validator's parse-and-cache flow without its cache check (see the Critical item). No dead code found.
- **Security:** I found no new vulnerability. The CSRF middleware's form check was already case-insensitive, so newly accepting mixed-case types in `parseBody()` opens no gap there.
- **Performance:** one memory cost for large uploads (Optional above).

### Verification

- **Tests run:** `body`, `buffer`, `validator`, `request` and `method-override` with vitest, project `main`, on Node 24.21.0: 5 files, 155 passed, 1 skipped.
- **Probes:** I bundled the same scratch script against `main` and `review-head` to compare the order of body reads and the header variants.
- **Condition inversion experiment not done:** the task does not explicitly permit testing a mutated disposable copy. My statements about which tests would catch a reverted change come from reading and probes, not mutation.
- **Not run:** build, type check, lint, the full suite, and the Deno, Bun, Workers, Lambda and other runtime suites.
- **Author's account:** the PR's "Add tests" and "Run tests" boxes are unchecked and no manual testing is described, although tests were added. The description does not explain why `parseBody()` stopped using `request.formData()`.
