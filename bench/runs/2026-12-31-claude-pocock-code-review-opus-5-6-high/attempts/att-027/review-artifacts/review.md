# Code review: `main...review-head` (5226d416, honojs/hono#5067)

Fixed point: `main` (97287029). One commit, 6 files. Spec: originating issue honojs/hono#5060.

## Standards

### (a) Documented-standard violations

**1. The new body-cache path has no tests, and it breaks an existing call order. `src/utils/body.ts:125-132`**

- **Severity:** hard violation.
- **Standard:** `.github/pull_request_template.md`, "The author should do the following, if applicable: Add tests". It applies here because the hunk adds new behaviour.
- **What changed:** the commit does more than match case-insensitively. `parseFormData` now reads `arrayBuffer()` and writes `request.bodyCache.formData`:

```ts
const arrayBuffer = await (request as Request).arrayBuffer()
const formDataPromise = bufferToFormData(arrayBuffer, headers.get('Content-Type') || '')
if (request instanceof HonoRequest) {
  // Cache so that a later `c.req.formData()` reuses the already-consumed body
  request.bodyCache.formData = formDataPromise as unknown as FormData
}
```

- **Test gap:** all the new tests cover mixed-case headers. The new `parseBody` tests pass a plain `Request`, so they never reach the `HonoRequest` branch. No test calls `parseBody()` and `c.req.formData()` on the same form request, in either order.
- **Why it matters:** the gap hides a regression. The same script run against `main` and head gives:

| Handler sequence | Body | `main` | head |
|---|---|---|---|
| `c.req.formData()` then `c.req.parseBody()` | multipart | `{"a":"1"}` | throws `Failed to parse body as FormData.` (500) |
| `c.req.formData()` then `c.req.parseBody()` | urlencoded | `{"a":"1"}` | 200 with garbage: the raw multipart text as key and value |
| `c.req.text()` then `c.req.parseBody()` | both | throws | works (improvement, also untested) |
| `c.req.parseBody()` then `c.req.formData()` | both | works | works |

- **Cause:** when only `formData` is cached, `HonoRequest.arrayBuffer()` re-serialises it through `new Response(formData)`, which creates a new boundary. The result is then parsed with the original header's boundary or media type.
- **Fix:** reuse `request.bodyCache.formData` when it is set, before reading `arrayBuffer()`. Add tests in `src/request.test.ts` for `formData()` → `parseBody()`, `parseBody()` → `formData()` and `text()` → `parseBody()`, each with multipart and urlencoded bodies.

No other documented-standard violations were found. `docs/CONTRIBUTING.md` only requires that tests pass, and the focused ones do. `docs/MIGRATION.md` needs no change for this fix.

### (b) Baseline smells (all judgement calls)

**2. Possible Duplicated Code: reading and caching form data. `src/utils/body.ts:125-132` and `src/validator/validator.ts:115-121`**

- **Severity:** judgement call.
- The new hunk repeats the validator's sequence of `arrayBuffer()`, `bufferToFormData(...)`, then storing in `bodyCache.formData`.
- **Why it matters:** the copies already differ. The validator checks `bodyCache.formData` first and `body.ts` does not, which is the cause of Standards finding 1. The validator also stores the resolved `FormData`, while `body.ts` stores a promise.
- **Fix:** extract one helper that checks the cache, reads, parses and stores, and call it from both places. The validator can keep its own `HTTPException` wrapping.

**3. Possible Duplicated Code / Shotgun Surgery: media-type normalisation written three ways, with one site missed. `src/utils/body.ts:104`, `src/utils/buffer.ts:113`, `src/validator/validator.ts:24-26`**

- **Severity:** judgement call.
- `src/utils/body.ts:104`: `contentType?.split(';')[0].trim().toLowerCase()`
- `src/utils/buffer.ts:113`: `contentType.replace(/^[^;]+/, (mediaType) => mediaType.toLowerCase())`
- `src/validator/validator.ts:24-26`: the `/i` flag on three regexes
- **Why it matters:** "media types are case-insensitive" has no single home, so call sites are easy to miss. `src/middleware/method-override/index.ts:74` and `:92` (not in the diff) still use case-sensitive `contentType?.startsWith(...)`. Running it confirmed that `_method=DELETE` with `Application/X-WWW-Form-Urlencoded` is not overridden and runs the POST handler. `main` does the same, so this is an existing gap and not a regression.
- **Fix:** add a small shared helper, such as `getMediaType(contentType)`, and use it in `body.ts` and `method-override`. The validator regexes also check parameters, so `/i` is reasonable there. The method-override change could be a follow-up.

**4. Possible Primitive Obsession (minor): a cast hides what the cache holds. `src/utils/body.ts:130`**

- **Severity:** judgement call (minor).
- Hunk: `request.bodyCache.formData = formDataPromise as unknown as FormData`
- **Why it matters:** `BodyCache` is typed as holding a `FormData`, but this stores a `Promise<FormData>`, and the double cast silences the compiler. The type was already loose: `#cachedBody` in `src/request.ts` stores promises, and the validator stores a resolved value. This hunk adds another workaround.
- **Fix:** type the entries as `T | Promise<T>` in `src/request.ts`, or put the write inside the helper from Standards finding 2 so the cast exists once.

## Spec

**The case-insensitive matching the issue asked for works.** The commit also rewrites how `parseBody()` reads the body, which wasn't requested and breaks calls that work on `main`.

One probe script was bundled against `main` and against head and run on Node v24.21.0. Every before/after result below comes from that run unless marked as reasoned.

### (a) Missing or partial requirements

None. `parseBody()`, `validator('json')` and `validator('form')` all accept mixed-case media types at head, where they returned `{}` on `main`. Multipart boundary values are preserved. All three suggested tests are present.

### (c) Looks implemented, but wrong

**1. `parseBody()` after `c.req.formData()` now returns garbage or throws (regression, most serious). `src/utils/body.ts:126-127`**

- **Spec:** "Parameter values such as multipart boundaries should remain intact." The issue is also about handlers receiving "`{}` or unvalidated empty data instead of the request body".
- **Input:** a normal lower-case request, with a handler that runs `await c.req.formData(); await c.req.parseBody()`.

| Request | `main` | head |
|---|---|---|
| urlencoded `message=hello&n=1` | `{"message":"hello","n":"1"}` | 200 with a garbage key: `{"------formdata-undici-…\r\nContent-Disposition: form-data; name": "\"message\"…"}` |
| multipart | parsed correctly | `TypeError: Failed to parse body as FormData.` (500) |

- **Same failure in two other cases:** `Promise.all([c.req.formData(), c.req.parseBody()])`, and middleware that calls `c.req.formData()`, then `validator('form')`, then `parseBody()` in the handler.
- **Cause:** `request.arrayBuffer()` goes through `HonoRequest.#cachedBody` in `src/request.ts`. With only `formData` cached, that re-serialises it as multipart with a new boundary. `bufferToFormData` then parses those bytes using the original `Content-Type` header. On `main`, `.formData()` returned the cached object.
- **Why it matters:** ordinary lower-case requests are affected, and the urlencoded case corrupts data without an error.
- **Fix:** restore `const formData = await (request as Request).formData()` and keep only the guard change. If the buffer approach stays, use `request.bodyCache.formData` first when it exists, as `validator.ts:115` does.

**2. Concurrent `parseBody()` and `formData()` now throws (regression). `src/utils/body.ts:126-132`**

- **Spec:** "Supported media type matching should be case-insensitive for the media type portion." Nothing there calls for a change to body caching.
- **Input:** `await Promise.all([c.req.parseBody(), c.req.formData()])`, lower-case urlencoded or multipart.
- **Result:** `main` resolves both. Head throws `TypeError: Content-Type was not one of "multipart/form-data" or "application/x-www-form-urlencoded".`
- **Cause:** `bodyCache.formData` is only set after `await arrayBuffer()`. In between, only `arrayBuffer` is cached, so `formData()` runs `new Response(buffer).formData()` with no content type.
- **Fix:** the same revert as Spec finding 1. A cache check alone does not fix this one; the `formData` promise would have to be cached synchronously, before any `await`.

**3. The guard changed from prefix match to exact match, so some accepted headers now give `{}` (regression, low frequency). `src/utils/body.ts:104-106`**

- **Spec:** "Case-only variants of supported content types are silently skipped by Hono parser/validator logic, so handlers can receive `{}`…"
- **Input and result:**

| `Content-Type` | `main` | head |
|---|---|---|
| `application/x-www-form-urlencoded, application/x-www-form-urlencoded` (a duplicated header after joining) | parsed | `{}` |
| `application/x-www-form-urlencoded,` | parsed | `{}` |
| `application/x-www-form-urlencoded charset=UTF-8` (missing `;`) | `TypeError` | `{}` |

- **Why it matters:** the platform parser accepts the first two, so this adds the same silent skip the issue reports. The third turns a visible error into empty data. Exact matching is stricter and defensible, but it wasn't requested.
- **Fix:** keep the prefix semantics: `const ct = contentType?.toLowerCase()`, then the two original `startsWith` checks. The lowercased copy is used only for matching, so the boundary is untouched.

### (b) Not asked for (scope creep)

**4. The `parseFormData` rewrite and cache write are unnecessary for this issue. `src/utils/body.ts:125-132`; related test edit at `src/utils/body.test.ts:84-92`**

- **Spec:** "Normalize or parse the media type portion before matching, for example by lowercasing only the part before `;`."
- **It isn't needed on Node:** `main` plus only a lowercased `startsWith` guard and the `/i` regexes fixed every mixed-case probe, and nothing else differed from `main`. This is confirmed on Node 24 only; Bun, Deno and Workers could not be tested. If one of them rejects mixed-case types in `formData()`, the `bufferToFormData` normalisation (`src/utils/buffer.ts:113`) is worth keeping for the validator.
- **Side effects:**
  - It causes Spec findings 1 and 2.
  - `parseBody()` no longer calls `.formData()` on a `Request` passed to it, so a request with a stubbed `formData()` now yields `{}`. The existing test "should not update file object properties" used such a stub and was rewritten in this commit.
  - The raw `ArrayBuffer` now stays in `bodyCache` beside the parsed `FormData`, so large uploads hold more memory (reasoned, not measured).
- **Some of it is an improvement:** `parseBody()` after `text()` or `arrayBuffer()` now works instead of throwing. `text()` and `cloneRawRequest()` after `parseBody()` now see the original bytes. These are worth having, but in a separate change with its own tests.
- **Fix:** revert `parseFormData` and the test edit, and keep the guard, the regex flags and the new mixed-case tests. Add a regression test for `formData()` followed by `parseBody()`, for both urlencoded and multipart.

## Summary

**Standards:** 4 findings (1 hard violation, 3 judgement calls); worst is the untested body-cache path in `parseFormData`, which hides a broken `formData()` → `parseBody()` order. **Spec:** 4 findings (3 wrong implementation, 1 scope creep); worst is `parseBody()` returning corrupted data or throwing after `c.req.formData()` on ordinary lower-case requests.

Checks run: the focused `body`, `buffer`, `validator`, `request` and `method-override` tests pass at head (155 passed, 1 skipped). The full test suite, lint and format were not run.
