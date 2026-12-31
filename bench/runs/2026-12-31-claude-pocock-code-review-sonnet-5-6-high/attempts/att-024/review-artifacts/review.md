## Standards

**Documented-standard breaches: none found.**

- `docs/CONTRIBUTING.md` asks only that PRs pass `bun run test`. The Standards reviewer did not run it.
- The PR template's "Add tests" item is met: there are new tests for `parseBody`, `bufferToFormData` and the validator. `parseFormData` already has JSDoc.
- Formatting and lint are left to tooling.

### Baseline smells (all judgement calls)

**1. Possible Duplicated Code: media-type normalisation is done three different ways**

- `src/utils/body.ts:104`: `const mediaType = contentType?.split(';')[0].trim().toLowerCase()`
- `src/utils/buffer.ts:113`: `'Content-Type': contentType.replace(/^[^;]+/, (mediaType) => mediaType.toLowerCase())`
- `src/validator/validator.ts:24-26`: the `/i` flag added to `jsonRegex`, `multipartRegex` and `urlencodedRegex`
- **Why it matters:** "Which media type is this, ignoring case" is now answered separately in each place, and the answers can differ. For example, `body.ts` trims whitespace but the regexes don't. `src/middleware/method-override/index.ts:74` and `:91` (unchanged) still use case-sensitive `startsWith`. So `Multipart/Form-Data` is accepted by `parseBody` and the validator but silently skipped by method override.
- **Fix:** Add one small media-type helper and use it in `body.ts` and method override. The regexes and the boundary-preserving rewrite can stay where they are.

**2. Possible Duplicated Code: header lookup repeated within `body.ts`**

- `src/utils/body.ts:101` and `:125`: `const headers = request instanceof HonoRequest ? request.raw.headers : request.headers`
- **Why it matters:** `parseBody` has already read `Content-Type`, then `parseFormData` works it out again.
- **Fix:** Pass `contentType` from `parseBody` into `parseFormData`.

**3. Possible Duplicated Code / Feature Envy: form-data parse-and-cache**

`src/utils/body.ts:126-132`:

```ts
const arrayBuffer = await (request as Request).arrayBuffer()
const formDataPromise = bufferToFormData(arrayBuffer, headers.get('Content-Type') || '')
if (request instanceof HonoRequest) {
  // Cache so that a later `c.req.formData()` reuses the already-consumed body
  request.bodyCache.formData = formDataPromise as unknown as FormData
}
```

- **Why it matters:** This repeats the sequence at `src/validator/validator.ts:119-121` (`arrayBuffer()`, `bufferToFormData`, write `bodyCache.formData`). Both callers manage `HonoRequest`'s cache from outside. They also store different things, a promise here and a resolved value there. The `as unknown as FormData` cast hides that, although `#cachedBody` in `request.ts` also stores promises under value types.
- **Fix:** Move "get cached form data, or parse and cache it" into one method or helper next to `bodyCache`, and call it from both places.

### Outside the Standards axis, but important: likely regression

The Standards reviewer found this by reading the code and did not run it.

`src/utils/body.ts:126`: if `c.req.formData()` runs before `c.req.parseBody()`, only `bodyCache.formData` is set.

- `arrayBuffer()` then goes through `#cachedBody` (`src/request.ts:228-235`), which builds `new Response(formData).arrayBuffer()`. That re-serialises the body as multipart with a **new boundary**.
- `parseFormData` parses those bytes using the **original** `Content-Type` header. A multipart request's old boundary won't match, and a urlencoded request's bytes are now multipart. I'd expect a throw or garbage fields.
- Before this change, `parseBody` called `request.formData()`, which returned the cached value.

**Fix:** Reuse `request.bodyCache.formData` when it exists, before calling `arrayBuffer()`, and add a test for `formData()` followed by `parseBody()`.

## Spec

Spec source: issue `honojs/hono#5060`.

The requested behaviour works, but the diff also rewrites how `parseBody()` reads the body, and that rewrite introduces a serious regression.

The Spec reviewer verified this by bundling one probe script against both the head and `main` sources and running it on Node v24.21.0. The `body`, `buffer` and `validator` tests pass on head (106 passed, 1 skipped), but none of them covers the failures below.

### (a) Missing or partial requirements

None. `parseBody()`, `validator('json')` and `validator('form')` now accept mixed-case media types, multipart boundaries stay intact, and the suggested tests are present.

Outside the spec's scope, for information only: `src/middleware/method-override/index.ts:74,92` still matches case-sensitively. With `Application/X-WWW-Form-Urlencoded` and `_method=DELETE`, the request is still routed as POST on both `main` and head. The issue names only `parseBody` and `validator`, so this is a possible follow-up.

### (b) Behaviour that wasn't asked for, and (c) wrong implementation

**1. (b/c) Critical: `c.req.formData()` followed by `c.req.parseBody()` is broken**

- **Where:** `src/utils/body.ts:125-131`
- **Spec:** "Supported media type matching should be case-insensitive for the media type portion. Parameter values such as multipart boundaries should remain intact." The suggested fix is only to "Normalize or parse the media type portion before matching".
- **Cause:** `parseFormData` now calls `request.arrayBuffer()` and re-parses, instead of calling `request.formData()`. If only `formData` is cached, `HonoRequest#cachedBody` rebuilds the bytes with `new Response(formData).arrayBuffer()`. That produces multipart with a new boundary, which is then parsed using the original `Content-Type`.
- **Effect (verified, ordinary lower-case headers):**

| Sequence | `main` | head |
|---|---|---|
| multipart: `formData()` then `parseBody()` | `{"a":"1"}` | 500 `Failed to parse body as FormData` |
| urlencoded `a=1`: `formData()` then `parseBody()` | `{"a":"1"}` | **200 with garbage**: one key starting `------formdata-undici-…\r\nContent-Disposition: form-data; name` |

The same happens when a middleware calls `formData()`, then `validator('form')` runs, then the handler calls `parseBody()`. Any app where an earlier middleware reads `c.req.formData()` is affected, and the urlencoded case corrupts data silently.

- **Fix:** go back to `await (request as Request).formData()` in `parseFormData`. On Node 24 the platform call already accepts mixed-case urlencoded and multipart types (verified), so changing the guard is enough for `parseBody`. If another runtime needs the manual normalisation, check `request.bodyCache.formData` first and reuse it. Add a regression test for `formData()` then `parseBody()`.
- **Related:** the diff also removes the `req.formData` mock from the "should not update file object properties" test (`src/utils/body.test.ts:84`), apparently because `parseBody` no longer calls that method.

**2. (b) Medium: other side effects of the same rewrite**

- **Where:** `src/utils/body.ts:125-131`
- **Spec:** nothing asks to change how the body is read or cached.
- **Binary uploads (verified):** `c.req.text()` then `parseBody()` with file bytes `[255,254,0,128]`:
  - `main` throws a `TypeError` (500).
  - Head returns 200 with `[239,191,189,239,191,189,0,239,191,189]`, so the file is silently corrupted.
  - For text-only fields, this sequence now succeeds where `main` threw.
- **`blob()` type (verified):** after `parseBody()`, `(await c.req.blob()).type` is now `""`. On `main` it was `multipart/form-data;boundary=…`.
- **Memory (from reading the code, not measured):** the raw `ArrayBuffer` now stays in `bodyCache` alongside the parsed `FormData` for the whole request, which matters for large uploads.
- **Fix:** same as finding 1.

**3. (b) Low: exact matching rejects a header that `main` accepted**

- **Where:** `src/utils/body.ts:104-106`
- **Spec:** "case-insensitive for the media type portion."
- **Effect (verified):** `application/x-www-form-urlencoded, application/x-www-form-urlencoded`, which is how duplicate `Content-Type` headers get joined, returned `{"a":"1"}` on `main` and returns `{}` on head. That is the same silent empty result the issue complains about.
- **Related:** `…urlencodedx` now returns `{}` where `main` threw, which is a harmless tightening.
- **Fix:** accept this if the stricter match is intended. Otherwise, lower-case the media type portion and keep the previous `startsWith` checks.

**Summary:** Standards: 4 findings (0 documented-standard breaches, 3 judgement-call smells, 1 likely regression noted outside the axis), worst: that `formData()` then `parseBody()` regression. Spec: 3 findings plus 1 informational note, worst: the Critical `formData()` then `parseBody()` regression.
