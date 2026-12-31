# Code review: `main...review-head` (`5226d416`)

The mixed-case matching that #5060 asks for works, and all three suggested tests are present. The commit also rewrites how `parseBody()` reads the body. That rewrite breaks `c.req.formData()` followed by `c.req.parseBody()` for ordinary lower-case requests.

The `body`, `buffer`, `validator` and `request` test files pass (144 passed, 1 skipped). They do not cover the broken call orders. I re-ran the reproductions for Spec 1 and 2 on both branches (Node) and they hold.

## Standards

**Documented-standard violations: none.** The sources were `docs/CONTRIBUTING.md` and `.github/pull_request_template.md`. Tests were added, and Prettier and ESLint report no errors on the files checked. The full `bun run test` was not run, because bun is unavailable here.

The four findings below are baseline smells, so all are judgement calls.

1. **Possible Duplicated Code: media-type normalisation is written three ways** — `src/utils/body.ts:104`, `src/utils/buffer.ts:113`, `src/validator/validator.ts:24-26` (judgement call)

   ```ts
   // body.ts
   const mediaType = contentType?.split(';')[0].trim().toLowerCase()
   // buffer.ts
   'Content-Type': contentType.replace(/^[^;]+/, (mediaType) => mediaType.toLowerCase()),
   // validator.ts
   const multipartRegex = /^multipart\/form-data(;\s?boundary=[a-zA-Z0-9'"()+_,\-./:=?]+)?$/i
   ```

   - **Why it matters:** "media types are case-insensitive" is one rule with three implementations that can drift apart. An existing sibling already lacks it: `src/middleware/method-override/index.ts:74` and `:92` still use a case-sensitive `contentType?.startsWith(...)`, so a mixed-case form request skips the method override. That code predates this diff and is outside the issue's scope.
   - **Suggested fix:** extract a small helper such as `getMediaType(contentType)` for `body.ts`, and use it in `method-override` as a follow-up. `bufferToFormData` must keep the parameters, so it could share only the lower-casing step. The validator regexes also check parameters, so `/i` is reasonable there.

2. **Possible Duplicated Code: the buffer, parse and cache sequence is repeated from the validator** — `src/utils/body.ts:125-132` (judgement call)

   ```ts
   const arrayBuffer = await (request as Request).arrayBuffer()
   const formDataPromise = bufferToFormData(arrayBuffer, headers.get('Content-Type') || '')
   if (request instanceof HonoRequest) {
     // Cache so that a later `c.req.formData()` reuses the already-consumed body
     request.bodyCache.formData = formDataPromise as unknown as FormData
   }
   ```

   - **Why it matters:** this mirrors `src/validator/validator.ts:115-121`, and the copies already differ. The validator checks `bodyCache.formData` first and this copy does not. The validator caches a resolved `FormData`, while this copy caches a promise hidden behind `as unknown as FormData`.
   - **Suggested fix:** share one "get cached or parse form data" helper between both callers. At minimum, check the cache first here.

3. **Possible Feature Envy: `parseFormData` manages `HonoRequest`'s cache** — `src/utils/body.ts:125-131` (judgement call)

   ```ts
   const headers = request instanceof HonoRequest ? request.raw.headers : request.headers
   // ...
   if (request instanceof HonoRequest) {
     request.bodyCache.formData = formDataPromise as unknown as FormData
   }
   ```

   - **Why it matters:** `HonoRequest.#cachedBody` owns the caching rules, and this utility now writes to that cache from outside. The header lookup also repeats line 101, whose caller already holds `contentType`. The validator already writes to `bodyCache` directly, so there is precedent and this is the weaker of the two `body.ts` smells.
   - **Suggested fix:** pass `contentType` into `parseFormData` to remove the second lookup. Consider moving cached form parsing onto `HonoRequest`.

4. **Possible Duplicated Code in tests: mixed-case multipart setup** — `src/utils/body.test.ts:60-66`, `src/validator/validator.test.ts:312-322` (judgement call, minor)

   ```ts
   const contentType = source.headers
     .get('Content-Type')!
     .replace('multipart/form-data', 'Multipart/Form-Data')
   ```

   - **Why it matters:** both tests build a source request, rewrite its header and resend its `arrayBuffer()`. The cost is small.
   - **Suggested fix:** optional. Use a literal body with a fixed boundary, as the new `buffer.test.ts` case does.

The Standards reader also reproduced a behavioural regression that is outside this axis. It is the multipart case of Spec 1, so it is reported there and not counted here.

## Spec

Spec source: issue #5060, "parseBody and validator skip mixed-case Content-Type media types".

**(a) Missing or partial requirements: none.**

1. **(c) `parseBody()` after `c.req.formData()` now throws or returns garbage** — `src/utils/body.ts:126-127`

   > Parameter values such as multipart boundaries should remain intact.

   Reproduced with ordinary lower-case headers, using `await c.req.formData()` and then `c.req.parseBody()`:

   | Request | `main` | `review-head` |
   | --- | --- | --- |
   | multipart, `boundary=AbC` | `{"message":"hello"}` | throws `Failed to parse body as FormData.` (500) |
   | urlencoded, `message=hello` | `{"message":"hello"}` | 200 with `{"------formdata-undici-…\r\nContent-Disposition: form-data; name": "\"message\"…"}` |

   - **Cause:** `parseFormData` now calls `request.arrayBuffer()` without checking `bodyCache.formData`. When only `formData` is cached, `HonoRequest.#cachedBody` (`src/request.ts:228-235`) re-serialises it as multipart with a new random boundary. Those bytes are then parsed using the original `Content-Type`, which no longer matches.
   - **Why it matters:** requests that worked before now fail, for example when a middleware reads `c.req.formData()` and the handler calls `parseBody()`. The urlencoded case silently returns corrupt data with a 200. No test covers this order.
   - **Suggested fix:** go back to `await (request as Request).formData()` and keep only the guard change (see Spec 3). If the buffer approach stays, use `bodyCache.formData` first when it is set, as `src/validator/validator.ts:115` does. Add a `formData()` then `parseBody()` test for both media types.

2. **(c) Concurrent `parseBody()` and `formData()` now throws** — `src/utils/body.ts:126-131`

   > Normalize or parse the media type portion before matching

   `Promise.all([c.req.parseBody(), c.req.formData()])` returns both results on `main`. On `review-head` it fails with `Content-Type was not one of "multipart/form-data" or "application/x-www-form-urlencoded"`, for both media types.

   - **Cause:** `bodyCache.arrayBuffer` is set immediately, but `bodyCache.formData` is set only after the first `await`. A `c.req.formData()` call in between builds `new Response(buffer).formData()` with no `Content-Type`.
   - **Why it matters:** it is another regression for lower-case requests from the same rewrite, though a less common pattern than Spec 1.
   - **Suggested fix:** reverting the rewrite fixes this too. Otherwise, assign the `bodyCache.formData` promise synchronously, before any `await`.

3. **(b) The body-reading rewrite was not requested** — `src/utils/body.ts:125-132`, with the test rewritten at `src/utils/body.test.ts:84-92`

   > Normalize or parse the media type portion before matching, for example by lowercasing only the part before `;`.

   The issue also says these requests "can be parsed by the platform `Request`", so only the guard was wrong. The diff additionally makes these changes:

   - `parseBody()` no longer calls `request.formData()`. It reads an `ArrayBuffer`, rebuilds a `Response` and writes to `bodyCache`.
   - A plain `Request` with an overridden `formData()` no longer has that method called. The existing "should not update file object properties" test mocked it, and the diff removes that mock.
   - After `parseBody()`, `c.req.blob()` has an empty `type`. On `main` it was `multipart/form-data;boundary=…`.
   - Some side effects are improvements: `text()` or `arrayBuffer()` followed by `parseBody()` now works where `main` threw.

   - **Why it matters:** this rewrite causes Spec 1 and 2. In a scratch copy with the new guard and the old `formData()` call, every mixed-case `parseBody` and `validator` probe passed and both regressions disappeared. That was tested on Node only.
   - **Suggested fix:** revert `parseFormData` and restore the original test. If the cache improvements are wanted, put them in a separate PR with ordering tests. If another runtime needs the buffer approach, say so in the PR and fix Spec 1 and 2.

## Summary

Standards: 4 findings, all judgement calls; the worst is the form parse-and-cache sequence copied from the validator without its cache check (Standards 2). Spec: 3 findings; the worst is `parseBody()` after `c.req.formData()` throwing on multipart and returning corrupt data on urlencoded (Spec 1).
