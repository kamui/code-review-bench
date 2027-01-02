# Review: honojs/hono#5067 — normalize Content-Type media type for case-insensitive matching

**Reviewed ref:** `review-head` = `5226d4165d48643586152614cbd07422a0ab7a22` (matches the PR head; `git status --short` was empty before and after the review). Base: `main` = `9728702911073aec5a63a3ba2840b7240e5d3205` (merge-base). Range: `main...review-head`, 6 files.

**Verdict: Request changes.** The media-type guard fix is correct for the cases in #5060. But the change also rewrites `parseFormData()`, and that rewrite breaks a pattern that works on `main`: `c.req.formData()` followed by `c.req.parseBody()`.

The PR packet records this PR as merged on 2026-07-01. This recommendation applies to the reviewed head, and a follow-up fix is needed.

## Findings

**Critical:** `c.req.parseBody()` now fails after `c.req.formData()` on the same request, a pattern that works on `main`. `parseFormData()` (`src/utils/body.ts:125-132`) reads `arrayBuffer()` and stores a `Promise<FormData>` in `bodyCache.formData`. When `formData` is already cached, `#cachedBody('arrayBuffer')` (`src/request.ts:228-230`) rebuilds the body from the cached `FormData` via `new Response(formData)`, which gets a new multipart boundary. `bufferToFormData` then parses that body with the original `Content-Type` boundary. Probe results, `main` vs `review-head`: multipart gives 200 `{'foo':'bar'}` vs 500 (`no boundary found in multipart body`). Urlencoded gives 200 `{'foo':'bar'}` vs 200 with garbage keys (`Content-Disposition: form-data; name` as a key), which is silent corruption. The rewrite is not needed for the fix: native `Request.formData()` accepts `Application/X-WWW-Form-Urlencoded` and `Multipart/Form-Data` on this runtime (Node v24.21.0), so the media-type guard alone fixes the issue. Restore `(request as Request).formData()` in `parseFormData()` and keep only the guard change.

**Required:** No test covers the regressed path. The new tests in `src/utils/body.test.ts` and `src/validator/validator.test.ts` each parse one body, and I found no existing test in `src/request.test.ts` that combines `formData()` with a later `parseBody()`. Add cases for `await c.req.formData(); await c.req.parseBody()` with multipart and urlencoded bodies. The probe shows these fail on `review-head` and pass on `main`. Anchor: `src/utils/body.test.ts:45`.

**Consider:** `formDataPromise as unknown as FormData` (`src/utils/body.ts:130`) hides a contract mismatch. `bodyCache.formData` is typed `FormData`, but `parseFormData()` stores a Promise, while the validator (`src/validator/validator.ts:121`) stores an awaited `FormData`. `#cachedBody` assumes a Promise when another key is already cached. That mismatch is the mechanism behind the Critical finding. Removing the cache write (per the Critical fix) removes the cast.

**Optional (pre-existing):** `src/middleware/method-override/index.ts:74` and `:92` still match `Content-Type` with case-sensitive `startsWith('multipart/form-data')` and `startsWith('application/x-www-form-urlencoded')`, so mixed-case form bodies skip method override. This is the same bug class as #5060. It predates this change and is outside the issue's listed scope. A follow-up could reuse the same media-type normalization.

## Five-axis summary

- **Correctness:** Critical and Required findings above. The guard (`split(';')[0].trim().toLowerCase()`) and the `/i` regex flags are correct for the issue's cases.
- **Readability:** one Consider item (the cast). Otherwise clear.
- **Architecture:** the `parseFormData()` rewrite is a refactor bundled into a bug fix, and it is the root of the Critical finding. Separate refactoring from the fix.
- **Security:** no new issue found. The body is still fully buffered, as `formData()` also does.
- **Performance:** one extra full-body copy (`arrayBuffer()` then `new Response`). Not a hot-path concern for form bodies. No finding.

Notes that are not findings: the `bufferToFormData` lowercasing is defensive. It was not needed on this runtime, where native `Response.formData()` accepted mixed-case media types. The `'should not update file object properties'` test lost its `formData` mock because of the `parseFormData()` rewrite. It still asserts the same behavior on real `FormData`.

## Verification

- **Clean ref:** confirmed. `git status --short` empty; `HEAD` equals the PR head.
- **Focused tests** (`./node_modules/.bin/vitest --run --project main --coverage.enabled=false src/utils/body.test.ts src/utils/buffer.test.ts src/validator/validator.test.ts src/request.test.ts`): 4 files passed, 144 tests passed, 1 skipped.
- **Scratch probe:** `git archive` exports of `main` and `review-head` `src/` were bundled with esbuild into the private work directory and run under Node. The clone was not modified. Results are in the Critical finding.
- **Native API check:** `Request.formData()` and `Response.formData()` accept mixed-case media types on Node v24.21.0.
- **Not done:** the condition-inversion (mutation) experiment. The task does not explicitly permit testing a disposable copy in the work directory, so I cannot report whether the new tests fail under inverted conditions. The suggested fix for the Critical finding was not verified end-to-end in a scratch copy. Other runtimes (Deno, Bun, Workers, Lambda) were unavailable.
- **PR body:** the author checklist is unchecked and the packet shows no test-run evidence from the author.

## Merge recommendation

**Request changes.** Block on the Critical finding: revert the `parseFormData()` rewrite and keep the guard change. Add the regression test (Required). The Consider and Optional items can follow separately.
