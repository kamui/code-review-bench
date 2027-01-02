## Review: fix(utils/body,validator): normalize Content-Type media type for case-insensitive matching (honojs/hono#5067)

**Reviewed ref:** `review-head` at `5226d4165d48643586152614cbd07422a0ab7a22`, range `main...review-head` (merge-base `9728702911073aec5a63a3ba2840b7240e5d3205`), 6 files, +107 / −18, one commit. `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after the tests and probes. The clone was not modified.

**Verdict: Request changes.** The case-insensitive matching itself is correct and does what #5060 asks. The PR also reroutes `parseBody` from `request.formData()` to `arrayBuffer()` + `bufferToFormData`, and that reroute breaks a call order that works on `main`.

### Context

- [x] I understand what this change does and why

Issue #5060: `parseBody()` and `validator()` matched `Content-Type` with lower-case literals, so `Application/JSON` or `Application/X-WWW-Form-Urlencoded` fell through to `{}`. The change does three things:

1. `src/validator/validator.ts:24-26` — adds the `i` flag to the three content-type regexes.
2. `src/utils/body.ts:104-106` — compares the lower-cased media type (text before `;`) by equality instead of `startsWith`.
3. `src/utils/body.ts:125-132` and `src/utils/buffer.ts:113` — `parseFormData` now reads `arrayBuffer()`, parses it with `bufferToFormData` (which lower-cases the media type, leaving parameters alone), and writes the promise into `HonoRequest.bodyCache.formData`.

Parts 1 and 2 are the fix. Part 3 is a change of parsing path that the PR description does not mention.

### Findings

Unprefixed comments are required changes. Findings 1–5 and 7–8 concern code this PR adds or changes; finding 6 is pre-existing.

1. **Critical:** `src/utils/body.ts:125-132` — **regression: `c.req.formData()` followed by `c.req.parseBody()` now throws or returns corrupted data.**

   `parseFormData` no longer calls `request.formData()`; it calls `request.arrayBuffer()` and re-parses those bytes against the *original* `Content-Type` header. When the only cached body is `formData`, `HonoRequest#cachedBody('arrayBuffer')` (`src/request.ts:228-235`) produces the bytes with `new Response(formData).arrayBuffer()`, which is always a fresh multipart serialization with a new boundary. Those bytes no longer match the original header, so:

   | Sequence on one `HonoRequest` | `main` | `review-head` |
   |---|---|---|
   | `await req.formData(); await req.parseBody()` — multipart | `{foo:'bar', file: File}` | throws `TypeError: Failed to parse body as FormData.` (`no boundary found in multipart body`) |
   | same — urlencoded | `{foo:'bar'}` | resolves with `{'------formdata-undici-…\r\nContent-Disposition: form-data; name': '"foo"\r\n\r\nbar\r\n…'}` |
   | app: middleware `await c.req.formData()`, handler `c.req.parseBody()` — multipart | 200 | 500 |

   Measured with a scratch probe bundled against both `main` and `review-head` sources (Node v24.21.0). The urlencoded case is the worse one: no error, just a wrong object handed to the handler. `validator('form')` is not affected because it checks `c.req.bodyCache.formData` first (`src/validator/validator.ts:115-116`); `parseFormData` skips that check.

   Fix: reuse the cached `FormData` before touching the buffer, as the validator does — e.g. at the top of `parseFormData`:

   ```ts
   if (request instanceof HonoRequest && request.bodyCache.formData) {
     return convertFormDataToBodyData<T>(await request.bodyCache.formData, options)
   }
   ```

   (Not executed here — the run does not permit testing a modified copy.) Alternatively keep `request.formData()` as on `main` and change only the guard in `parseBody`; on this runtime the platform already accepts `Multipart/Form-Data` and `Application/X-WWW-Form-Urlencoded`, so the guard change alone should satisfy the new `body.test.ts` cases (not run). If the buffer route is there for a runtime whose `formData()` is case-sensitive, say which one in the PR.

2. `src/utils/body.ts:128-131` — **the new `HonoRequest` cache branch has no test, and the broken call order above is untested.**

   The two new `parseBody` tests (`src/utils/body.test.ts:45-69`) and the rewritten one at line 84 all pass a raw `Request`, so `request instanceof HonoRequest` is never true in them. `src/request.test.ts:367-382` calls `req.parseBody()` on a `HonoRequest` but only as the *first* body read, and its follow-up assertions are `expect(async () => await req.text()).not.toThrow()`, which cannot fail (pre-existing: an async function never throws synchronously).

   Missing cases, to add under `describe('req.parseBody()')` in `src/request.test.ts`:
   - `formData()` then `parseBody()` returns the same fields, for multipart and for urlencoded (fails on `review-head` today).
   - `parseBody()` then `formData()` returns the parsed fields (pins the cache write at line 130).
   - `text()` then `parseBody()` and `parseBody()` then `text()` — both changed behavior in this PR (see FYI below) and are unpinned.

3. **Consider:** `src/utils/body.ts:126-127` — **every `parseBody()` call now re-parses the whole body, and the raw bytes stay cached next to the parsed `FormData`.**

   On `main` a second `c.req.parseBody()` returned the cached `FormData` promise. On `review-head` each call runs `new Response(arrayBuffer).formData()` again: three `parseBody()` calls on one multipart request made 3 `Response.prototype.formData` calls versus 0 re-parses on `main` (counted in the probe). In addition `bodyCache` now holds both `arrayBuffer` and `formData` for the life of the request (`["arrayBuffer","formData"]` vs `["formData"]`), so an upload is retained roughly twice — once as raw bytes, once as `File` parts. The memory effect is reasoned, not measured. The cache-first check suggested above removes the re-parse; the double retention is inherent to the buffer route (the validator already has it).

4. **Optional:** `src/utils/body.ts:125-131` — **near-duplicate of the validator's form-loading code, with a double cast.**

   "Get the `ArrayBuffer`, run `bufferToFormData` with the request's `Content-Type`, store the result in `bodyCache.formData`" now exists twice: here and in `src/validator/validator.ts:113-127`. The copies already differ — the validator checks the cache first and stores a resolved `FormData`; this one skips the check and stores a `Promise` through `as unknown as FormData`. That difference is the regression above. One helper that owns "FormData for a `HonoRequest`, cache-aware" (for example next to `bufferToFormData`, or as the single path behind `HonoRequest#formData`) would remove the cast and the second copy. Smaller point: `parseBody` has already read the `Content-Type` header at lines 101-102; pass it to `parseFormData` instead of resolving `headers` a second time at line 125.

5. **Optional:** `src/utils/buffer.test.ts:120-132` — **this test does not fail without the normalization it is named for, on the runtime the suite runs on.**

   A direct `new Response(buf, { headers: { 'Content-Type': 'Multipart/Form-Data; boundary=sampleBoundary' } }).formData()` — what `bufferToFormData` did on `main` — already returns `Hello` on Node v24.21.0, so removing the `.replace()` at `src/utils/buffer.ts:113` would leave this test green here. (Inferred from that probe; the suite was not run against a mutated file.) The test does guard the other direction: lower-casing the whole header makes the platform reject the body, so "keeping the boundary" is protected. If the normalization targets a specific runtime, a unit-level assertion on the header passed to `Response` (or a runtime-test for that platform) would pin it.

6. **FYI (pre-existing, not introduced here):** `src/middleware/method-override/index.ts:74` and `:92` still gate on `contentType?.startsWith('multipart/form-data')` / `startsWith('application/x-www-form-urlencoded')`. A form posted with `Multipart/Form-Data` or `Application/X-WWW-Form-Urlencoded` is therefore still not method-overridden, the same class of miss as #5060. Unchanged by this PR and outside the issue's stated scope (`parseBody` and `validator`); worth a follow-up so the three form-reading paths agree. `src/middleware/csrf/index.ts:29-30` already matches case-insensitively, so making `parseBody` case-insensitive does not open a gap there.

7. **FYI:** `src/utils/body.ts:126-131` — **the buffer route also changes three other call orders, all for the better, none mentioned or tested.** From the same before/after probe: `text()` then `parseBody()` threw on `main` (`Content-Type was not one of "multipart/form-data" or "application/x-www-form-urlencoded"`) and now parses; `parseBody()` then `text()` on a urlencoded body returned a multipart re-serialization on `main` and now returns the original `foo=bar`; `parseBody()` then `cloneRawRequest(req).formData()` threw on `main` and now works. These are real fixes riding along in a PR titled as a case-sensitivity fix.

8. **Nit:** The PR body is the unfilled template (`Fixes #5060` plus four unchecked boxes, including "Add tests" and "Run tests", although tests were added). The commit subject is good, but nothing records that `parseBody` stopped using `request.formData()` and now buffers and re-parses, or why. That is the part of this change with behavioral reach; it deserves two sentences, and arguably its own commit separate from the guard/regex change.

### Axis summary

**Correctness**
- [x] Change matches spec/task requirements — mixed-case JSON, urlencoded and multipart are accepted by `parseBody` and `validator`; multipart boundaries keep their case.
- [ ] Edge cases handled — `formData()` before `parseBody()` regresses (finding 1).
- [x] Error paths handled — malformed multipart through `HonoRequest.parseBody()` rejects with the same `TypeError` as on `main`; the cached promise is the awaited one, so no unhandled rejection.
- [ ] Tests cover the change adequately — findings 2 and 5.

Checked and ruled out: the `i` flag also makes the `boundary=` parameter name and the `+json` prefix case-insensitive, which is correct for media types and adds no backtracking (each repeated group starts at a `;` that `[^;]+` cannot consume). The switch from `startsWith` to equality in `parseBody` stops `multipart/form-data-x` from matching, which is a tightening. `validator('form')` then `c.req.parseBody()` still works (200 on both refs). The rewritten `should not update file object properties` test (`src/utils/body.test.ts:84-101`) drops a `formData` mock that the new code path would no longer reach and keeps the same assertions against a real body.

**Readability**
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [ ] No unnecessary complexity — the `as unknown as FormData` cast and the second header lookup (finding 4).

**Architecture**
- [ ] Follows existing patterns — copies the validator's buffer-and-cache sequence without its cache-first check (finding 4).
- [x] No unnecessary coupling or dependencies — no new dependencies; `utils/body` already imported `HonoRequest`.
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it — not a refactor PR, though part 3 would be cleaner as its own change.
- [x] No feature logic in shared modules; file stays within a healthy size (`body.ts` 240 lines, `validator.ts` 185).

**Security**
- [x] No secrets in code
- [x] Input validated at boundaries — the media type is compared exactly after normalization; parameters are passed through untouched.
- [x] No injection vulnerabilities
- [x] Auth checks in place — not applicable; the CSRF middleware's form check was already case-insensitive, so no new mismatch between what CSRF guards and what `parseBody` reads.
- [x] External data sources treated as untrusted

**Performance**
- [x] No N+1 patterns
- [ ] No unbounded operations — repeated `parseBody()` re-parses each time and the raw buffer is retained (finding 3).
- [x] Pagination on list endpoints — not applicable.

### Verification

- [x] Tests pass — `./node_modules/.bin/vitest --run --project main --coverage.enabled=false src/utils/body.test.ts src/utils/buffer.test.ts src/validator/validator.test.ts src/request.test.ts`: 4 files, 144 passed, 1 skipped, on `review-head` at `5226d416`.
- [ ] Build succeeds — not run; build, type-check and lint are outside this run's execution allowance.
- [x] Manual verification done — a scratch probe in the private work directory, bundled with esbuild once against the clone's `src` and once against a `git archive main src` extract, exercised 16 body-read sequences on Node v24.21.0; a second small probe called the platform `Response.formData()` directly. The table and numbers in findings 1, 3, 5 and 7 come from these.

Limits of this review:
- **Condition-inversion experiment not performed.** The skill asks for one added condition to be inverted and the suite re-run. The run forbids changing the clone and does not explicitly permit testing a modified copy, so no mutation was run. Findings 2 and 5 name the missing tests from reading the tests and from non-mutating probes instead.
- **Other runtimes not covered.** The Deno, Bun, Workers and Lambda runtime-tests are unavailable here. On Node v24.21.0 the platform's own `formData()` already accepts mixed-case media types, so whether the buffer route and the `buffer.ts` normalization are needed elsewhere could not be checked.
- **Author's verification story:** none given; the PR body is the unfilled template and there was no prior review or CI record in the packet.

### Verdict

- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

Merge recommendation: do not merge as is. Finding 1 needs the cache-first check (or a return to `request.formData()`), with the tests from finding 2. Everything else is optional. With that fixed, this is a clear improvement and should be approved.
