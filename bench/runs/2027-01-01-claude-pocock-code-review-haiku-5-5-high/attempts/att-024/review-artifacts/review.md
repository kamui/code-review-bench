# Code review: `main...review-head` (honojs/hono#5067)

Fixed point: `main` (9728702911073aec5a63a3ba2840b7240e5d3205). Head: `review-head` (5226d4165d48643586152614cbd07422a0ab7a22). One commit, 6 files, +107 / −18. No untracked files.

Spec source: originating issue honojs/hono#5060 (included in the packet; the PR body says "Fixes #5060").

## Standards

1. `src/utils/body.ts` ~L113-131 (`parseFormData`): hard violation, minor. The PR template checklist says "Add TSDoc/JSDoc to document the code" (`.github/pull_request_template.md`). The new side effect, `request.bodyCache.formData = formDataPromise as unknown as FormData` (L130), is not mentioned in the existing JSDoc, which documents only `@template`, `@param` and `@returns`. The checklist says "if applicable", and this change is applicable.
2. `src/utils/buffer.ts` L106-113 (`bufferToFormData`): hard violation, minor, same checklist item. The function's behaviour changes (it now lower-cases the media type), but it still has no TSDoc. The only documentation is the `//` comment added at L112.
3. Duplicated Code (judgement call): the "lower-case the media type" logic now exists in three forms across three files:
   - `src/validator/validator.ts` L24-26: `/i` flags on the three regexes.
   - `src/utils/body.ts` L104: `contentType?.split(';')[0].trim().toLowerCase()`.
   - `src/utils/buffer.ts` L113: `contentType.replace(/^[^;]+/, m => m.toLowerCase())`.
   
   The same concern is handled by three mechanisms, so a future change has to be made in all three places. Extracting one shared media-type helper (for example in `buffer.ts`) and calling it from `body.ts` and `bufferToFormData` would remove the duplication. The validator's `/i` flags already match `src/client/fetch-result-please.ts` L78, so the validator hunk does not breach a documented standard.
4. Duplicated Code (judgement call): `const headers = request instanceof HonoRequest ? request.raw.headers : request.headers` appears at `src/utils/body.ts` L101 (`parseBody`) and L125 (`parseFormData`, added by this change). Pulling it into one helper, or passing `headers` in, would remove the repeat.
5. Feature Envy / Message Chain (judgement call): `src/utils/body.ts` L129-131 reaches into `HonoRequest`'s `bodyCache` from outside the class and writes a `Promise` into a slot cast with `as unknown as FormData`. The cast hides that the stored value is a promise, and the caching logic belongs with `HonoRequest` rather than in a utility function. A method on `HonoRequest` would own that state.

No findings for the test files. Formatting and lint are tooling-enforced and were skipped. The CONTRIBUTING rule to run `bun run test` was not verified (the full suite was not run).

**Standards summary:** 5 findings (2 hard violations, minor; 3 judgement calls). Worst within the axis: finding 5, the `as unknown as FormData` cast at `src/utils/body.ts` L130, which stores a Promise in the `formData` cache slot. This is the same line where the Spec regression below originates.

## Spec

1. `src/utils/body.ts` L126-132 (`parseFormData`): category (c). Requirement R1: "parseBody() must match the media type case-insensitively (e.g. Application/X-WWW-Form-Urlencoded) for form parsing." The form is now matched, but the parse is wrong after `c.req.formData()`. `parseFormData` now reads `request.arrayBuffer()`, and `#cachedBody` rebuilds that from the cached `formData` when only `formData` is cached. The rebuilt body has a new multipart boundary (and is always multipart), so parsing it with the original request `Content-Type` yields garbage keys. On `main`, `parseFormData` called `request.formData()`, which reuses the cache and returns the right result.
   
   **Verified** by running a scratch script against `review-head` (`HonoRequest` over a `Request`):
   - Urlencoded body `foo=bar&baz=1`, `c.req.formData()` first, then `c.req.parseBody()`: returned `{"------formdata-undici-…\r\nContent-Disposition: form-data; name": "\"foo\"\r\n\r\nbar…"}` instead of `{foo:'bar', baz:'1'}`.
   - Multipart body, `c.req.formData()` first, then `c.req.parseBody()`: throws `TypeError: Failed to parse body as FormData` (cause: "no boundary found in multipart body").
   - Control cases without the prior `formData()` call are correct: fresh urlencoded `{"foo":"bar","baz":"1"}`, and mixed-case `Application/X-WWW-Form-Urlencoded` `{"foo":"bar"}`.
   
   The validator's `'form'` branch is not affected, because it checks `bodyCache.formData` first.
2. `src/utils/body.ts` L121-132 (the `parseFormData` rewrite): category (b). The spec only asks for the media-type check to be case-insensitive. The switch from `request.formData()` to `arrayBuffer()` + `bufferToFormData` + writing `bodyCache.formData` (with an `as unknown as FormData` cast on a Promise) is not requested. It is also the cause of finding 1.
3. `src/utils/body.test.ts` L84-92 (`should not update file object properties`): category (b). The existing test's `vi.spyOn(req, 'formData')` mock was removed and replaced with a real `FormData`. This was forced by the unrequested `parseFormData` rewrite (finding 2), not by R1–R5.
4. `src/utils/body.ts` L104-106 (`mediaType === …`): category (b), low severity. The old `startsWith` check also accepted values such as `multipart/form-data-foo` or `application/x-www-form-urlencodedX`. Exact equality on the media type now returns `{}` for them. R1 says non-matching types return `{}`, so this is consistent with the spec, but it is an unrequested tightening.

Requirements checked with no finding:
- **R1** (case-insensitive match, non-matching types still `{}`): matching is implemented; the form-parsing problem is finding 1.
- **R2** (`validator('json')` with `Application/JSON`): `jsonRegex` gets the `i` flag at `src/validator/validator.ts:24`. Covered by a new test in `validator.test.ts`.
- **R3** (mixed-case urlencoded/multipart in `validator('form')`): the `i` flag is on both regexes (`validator.ts:25–26`), and `bufferToFormData` lowercases the media type (`src/utils/buffer.ts:112–113`). Covered by new tests in `validator.test.ts`.
- **R4** (only the part before `;` is lowercased; boundary intact): `buffer.ts:113` uses `replace(/^[^;]+/, …)`, and the new `buffer.test.ts` case uses `--sampleBoundary`, which would fail if the boundary were lowercased.
- **R5** (regression tests): present in `body.test.ts`, `buffer.test.ts` and `validator.test.ts`. Nothing in the suggested list is missing.

(a) Missing or partial requirements: none.

**Spec summary:** 4 findings (finding 1 category (c), findings 2–4 category (b)). Worst within the axis: finding 1, the verified regression in `parseBody()` after `c.req.formData()`.
