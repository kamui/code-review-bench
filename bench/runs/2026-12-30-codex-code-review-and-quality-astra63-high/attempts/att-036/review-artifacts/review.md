## Review: Hono #5067 — Case-insensitive Content-Type matching

### Context

The change fixes the mixed-case examples in #5060 and preserves multipart boundary values. It also changes how `parseBody()` reads every supported form, including lowercase requests.

### Correctness and architecture

Both failures below are regressions. On `main`, `parseBody()` delegated to `request.formData()`, which reused an existing form or immediately cached the pending read. The fallback in `HonoRequest` predates this PR, but the new byte conversion makes these calls reach it.

**`src/utils/body.ts:126–130` — Reuse an existing `FormData` before reading bytes.** When middleware calls `await c.req.formData()` first, `c.req.arrayBuffer()` reserializes that cached form as multipart with a new boundary (`src/request.ts:228–234`). `parseBody()` then decodes those bytes with the original header. On Node, a lowercase multipart request threw `Failed to parse body as FormData`, and a URL-encoded request returned multipart framing as a field name instead of `message=hello`. Await an existing `bodyCache.formData` and pass it directly to `convertFormDataToBodyData`. Add `formData()` followed by `parseBody()` tests for both encodings.

**`src/utils/body.ts:126–130` — Share the pending form read before the first `await`.** With an empty cache, `Promise.all([c.req.parseBody(), c.req.formData()])` exposes only the `arrayBuffer` promise to the second reader. It calls `new Response(bytes).formData()` without a `Content-Type` and rejects for both form encodings, even though `parseBody()` succeeds. On a cache miss, store the promise returned by `request.arrayBuffer().then(...)` for the normalized form parse before yielding. Test that both concurrent readers return the same fields.

### Performance

**Optional:** `src/utils/body.ts:126–132` — Keep the native `formData()` path for ordinary uploads. Even a single `parseBody()` on a lowercase multipart request now retains the entire upload in `bodyCache.arrayBuffer` alongside the parsed form and constructs another `Response`. This increases memory use for large files. Use `request.formData()` when the media type is already lowercase and the body is unread. Reserve the buffer conversion for requests that need it.

### Readability and security

The exact media-type comparisons make the supported forms clear. The validator keeps its anchored checks, and the buffer helper lowercases only the portion before the first semicolon. I found no new security issue or orphaned code.

### Verification

- Verified a clean `review-head` at `5226d4165d48643586152614cbd07422a0ab7a22` before and after testing. The merge base matched `9728702911073aec5a63a3ba2840b7240e5d3205`. `git diff --check main...review-head` passed.
- Across the body, buffer, validator and request Vitest suites, 144 tests passed and one was skipped. The packet records no author test or build results.
- A separate Node 24.24.0 check reproduced both read-order failures and confirmed that `parseBody()` and the form validator preserved `sampleBoundary` with `Multipart/Form-Data`.
- The execution policy excluded the build and platform suites. I skipped condition inversion because the checkout was read-only and testing a disposable copy was not authorized.

### Verdict

**Request changes** — Fix both form-cache regressions and cover sequential and concurrent reads before merging.
