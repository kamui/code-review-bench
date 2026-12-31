# Code review: `main...review-head`

One commit (`5226d416`), six files. The spec is issue #5060. The behaviour differences below were reproduced by running the same requests through bundles of `main` and head on Node.

## Standards

No hard violations of a documented standard. Four judgement calls.

### 1. `src/utils/body.ts:128-131`: the new cache branch has no test (judgement call)

**Standard:** `.github/pull_request_template.md`, "Add tests" (qualified by "if applicable").

```ts
if (request instanceof HonoRequest) {
  // Cache so that a later `c.req.formData()` reuses the already-consumed body
  request.bodyCache.formData = formDataPromise as unknown as FormData
}
```

**Why it matters:** The new tests in `body.test.ts` pass only a plain `Request`, so they never enter this branch. The Standards reader replaced the assignment with a no-op in a scratch copy, and the whole `main` vitest project still passed. The behaviour the comment promises could break unnoticed.

**Fix:** Add a `HonoRequest` test that calls `parseBody()` and then `formData()`, for example in `src/request.test.ts`. Cover the reverse order too.

### 2. `src/utils/body.ts:113-120`: JSDoc omits the new side effect (judgement call, minor)

**Standard:** `.github/pull_request_template.md`, "Add TSDoc/JSDoc to document the code" (also "if applicable").

**Why it matters:** The block still says only "Parses form data from a request." The function now also writes to `request.bodyCache`. The inline comment partly covers this, and the function is private.

**Fix:** Add one sentence to the JSDoc about populating `bodyCache.formData`.

### 3. `src/utils/body.ts:104`, `src/utils/buffer.ts:113`: possible Duplicated Code, media-type normalisation (judgement call)

```ts
// body.ts
const mediaType = contentType?.split(';')[0].trim().toLowerCase()
// buffer.ts
'Content-Type': contentType.replace(/^[^;]+/, (mediaType) => mediaType.toLowerCase()),
```

**Why it matters:** The rule "the media type is everything before `;`, compared case-insensitively" is written two ways, and `validator.ts:24-26` expresses it a third way with `/i` flags. The versions already differ slightly, because only `body.ts` trims.

**Fix:** Share a small helper between `body.ts` and `buffer.ts`. The `/i` flags can stay. With only two short sites, leaving this as is would also be defensible.

### 4. `src/utils/body.ts:125`: possible Duplicated Code, header lookup repeated in caller and callee (judgement call)

Lines 101 and 125 are identical:

```ts
const headers = request instanceof HonoRequest ? request.raw.headers : request.headers
```

**Why it matters:** `parseBody` has already read and checked `contentType` before calling `parseFormData`, and it is the only caller. The second lookup forces a `|| ''` fallback on line 127 that can never be used.

**Fix:** Pass `contentType` into `parseFormData`, then delete the second lookup and the fallback.

## Spec

The case-insensitive matching the issue asked for works, and all the suggested tests are present. No requirements are missing. However, `parseFormData` was also rewritten, which the issue did not ask for, and that breaks existing lower-case requests.

### 1. `src/utils/body.ts:126-127`: `parseBody()` fails or returns garbage after `c.req.formData()` (implementation looks wrong; regression, high severity)

> "Parameter values such as multipart boundaries should remain intact."

> "handlers can receive `{}` or unvalidated empty data instead of the request body"

`parseFormData` now calls `request.arrayBuffer()` instead of `request.formData()`. If `formData` is the first cached body, `#cachedBody` in `src/request.ts` builds the buffer with `new Response(formData).arrayBuffer()`, which re-encodes the body as multipart with a new boundary. The new code then parses those bytes using the original `Content-Type` header, so the two no longer match.

Results for `await c.req.formData()` followed by `await c.req.parseBody()`:

| Request | `main` | head |
| --- | --- | --- |
| `multipart/form-data; boundary=AbC` | `{"a":"1"}` | throws `Failed to parse body as FormData.` (500) |
| `application/x-www-form-urlencoded`, `a=1` | `{"a":"1"}` | 200, with the raw multipart text as the key and value |

**Why it matters:** Ordinary lower-case requests that worked on `main` now break, for example when a middleware reads `c.req.formData()` before a handler calls `c.req.parseBody()`. The urlencoded case is worse because it returns wrong data with no error.

**Fix:** Restore `const formData = await (request as Request).formData()`. On Node the guard change at lines 104-106 is enough on its own, because native `formData()` accepts the mixed-case headers. If the buffer path is needed for other runtimes, use `bodyCache.formData` first when it exists, as `validator.ts:115-116` does. Either way, add a `formData()` then `parseBody()` test for both media types.

### 2. `src/utils/body.ts:125-132`: the body-reading and caching rewrite was not requested (scope creep, medium severity)

> "Normalize or parse the media type portion before matching, for example by lowercasing only the part before `;`."

The issue asks only for a change to matching. The diff also changes how the body is read and what is cached, for every form request. Besides Spec finding 1:

- **`text()` then `parseBody()` on a multipart upload:** this threw on `main`. It now succeeds but silently corrupts binary files: uploaded bytes `ff fe 00 80` came back as `ef bf bd ef bf bd 00 ef bf bd`.
- **`parseBody()` then `blob()`:** the blob's `type` was `multipart/form-data;boundary=…` and is now `""`.
- **`parseBody(request)` with a plain `Request`:** it no longer calls `request.formData()`, so anything that overrides or mocks that method is bypassed. The existing `dot` test in `src/utils/body.test.ts` had its `formData` mock removed for this reason.

**Why it matters:** Some side effects are improvements, such as `parseBody()` then `text()` returning the original body. They are still unrelated to the issue and untested here.

**Fix:** Revert this part, and propose the caching change separately with its own tests.

### 3. `src/utils/body.ts:104-106`: the `parseBody` guard changed from prefix match to exact match (scope creep, low severity)

> "Supported media type matching should be case-insensitive for the media type portion."

The issue asks for a change in case handling, not in strictness. These lower-case inputs now behave differently:

| `Content-Type` | `main` | head |
| --- | --- | --- |
| `application/x-www-form-urlencoded, application/x-www-form-urlencoded` (duplicate header, joined) | `{"a":"1"}` | `{}` |
| `multipart/form-data boundary=AbC` (missing `;`) | throws | `{}` |
| `application/x-www-form-urlencodedx` | throws | `{}` |

**Why it matters:** The first row loses data that the platform still parses. The other two replace a visible error with the silent `{}` the issue complains about. Exact matching is defensible, but it should be a deliberate choice.

**Fix:** Keep the prefix semantics with `contentType?.toLowerCase().startsWith(...)`. This lower-cases only a temporary copy, so the boundary is unaffected. Otherwise, state the stricter behaviour in the PR and test it.

## Summary

Standards: 4 findings, all judgement calls; the worst is the untested `bodyCache` branch (Standards 1). Spec: 3 findings; the worst is `formData()` then `parseBody()` now throwing or returning garbage (Spec 1).
