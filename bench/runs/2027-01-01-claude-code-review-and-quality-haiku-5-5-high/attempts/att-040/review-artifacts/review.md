# Review: honojs/hono#5067, normalize Content-Type media type for case-insensitive matching

**Reviewed ref:** `review-head` at `5226d4165d48643586152614cbd07422a0ab7a22`. The clone was clean (`git status --short` empty) and HEAD matches the pull-request head. Range `main...review-head`: one commit, 6 files, +107 / −18. Merge-base `9728702911073aec5a63a3ba2840b7240e5d3205`.

**Verdict:** Approve. No Critical or required items. The pull request is already merged, so the findings below are follow-ups.

## Verification performed

- Ran `./node_modules/.bin/vitest --run --project main --coverage.enabled=false` on `src/utils/body.test.ts`, `src/utils/buffer.test.ts` and `src/validator/validator.test.ts`. Result: 3 files passed, 106 tests passed, 1 skipped. The skipped test was not investigated.
- Probe in a scratch file under the work directory, Node v24.21.0. `new Response(...).formData()` and `new Request(...).formData()` both parse `Multipart/Form-Data; boundary=sampleBoundary` and `Application/X-WWW-Form-Urlencoded` with no normalization.
- Not run: the condition-inversion experiment. The execution allowance does not explicitly permit mutating a disposable copy of the source. The test-sensitivity statements below come from reading the assertions, plus the probe above.
- Not run: Deno, Bun, Workers and Lambda suites (unavailable).

## Findings

**Consider:** The `.toLowerCase()` added in `src/utils/buffer.ts:113` is not exercised by any test that would fail without it. On Node 24 the platform already accepts `Multipart/Form-Data`, so reverting the line to `contentType` leaves the new cases in `src/utils/buffer.test.ts:120` and `src/utils/body.test.ts:56` green. Either pin the normalization with a test that fails without it, or drop the line if it is unnecessary on supported runtimes.

**Consider:** `src/utils/body.ts:126` changes `parseFormData` from `request.formData()` to `arrayBuffer()` plus `bufferToFormData`. This affects every multipart and urlencoded `parseBody` call, not only mixed-case ones. Node already accepts mixed-case media types in `formData()` (see the probe), so the rewrite is not needed for the reported bug. It also buffers the whole body and re-wraps it in a new `Response`, adding one full in-memory copy per parse. The copy cost is estimated, not measured. The validator already uses this path, which is a plausible reason, but neither the commit nor the pull request states it. Either document the reason or restore `request.formData()` and keep only the media-type change in `parseBody`.

**Nit:** `src/utils/body.ts:130` stores the pending Promise in `request.bodyCache.formData` through `as unknown as FormData`. The validator (`src/validator/validator.ts`, around line 121) stores the resolved `FormData` in the same slot. Both work because `#cachedBody` returns whatever is cached and callers await it, but the double cast hides the representation. Store the awaited value, or widen the `BodyCache` type. The `headers` lookup at `src/utils/body.ts:125` also repeats the one in `parseBody` at line 101. Passing the content type in would remove it.

**Nit:** No file. The pull request body is only `Fixes #5060`, the template checklist is unchecked, and the single commit has no body. The subject line is clear, but two non-obvious decisions are not recorded: lowercasing only the media type before `;`, and rewriting the body read in `parseFormData`. Add a commit or pull-request body that states them.

**FYI:** `src/validator/validator.ts:24-26` matches media types with anchored regexes on the raw header. `parseBody` in `src/utils/body.ts:104` uses split, trim and lowercase. The two agree for real headers, since the Fetch spec trims header values, so there is no bug. Two matching rules for one concept can drift, so a shared media-type helper would be a reasonable later step.

**FYI (pre-existing, not introduced by this change):** `multipartRegex` in `src/validator/validator.ts:25` accepts only a `boundary=` parameter. A header such as `multipart/form-data; charset=utf-8` is therefore skipped by the validator, while `parseBody` accepts it. This was read from the regex and not executed. It is outside the scope of #5060.

## Five-axis summary

1. **Correctness:** Sound. Lowercasing only the media type keeps the boundary intact. A `null` Content-Type falls through to `{}`. Malformed multipart bodies still reject through the same error path. Removing the `toLowerCase()` in `body.ts` or the `/i` flags would fail the new tests, judged by reading the assertions.
2. **Readability:** Clear. See the `headers` nit above.
3. **Architecture:** `parseBody` and the validator now both go through `bufferToFormData`, which matches the existing validator path. Matching rules still differ (FYI above).
4. **Security:** No new input surface. The boundary parameter keeps its case.
5. **Performance:** The extra full-body copy in `parseFormData` is the only concern (Consider above).

## Pre-existing versus regression

No regressions found. The multipart parameter mismatch in the validator is pre-existing.

## Merge recommendation

**Approve.** The change fixes #5060 and includes regression tests for both `parseBody` and the validator. The two Consider items are worth doing as follow-ups, but neither blocks merge.
