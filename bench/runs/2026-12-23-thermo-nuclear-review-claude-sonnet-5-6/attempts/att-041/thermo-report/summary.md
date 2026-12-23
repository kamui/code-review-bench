# Thermo-nuclear review: `honojs/hono#5067`

Range: `9728702911..5226d4165d` (6 files).

The case-insensitive matching does what it says. The `parseBody()` rewrite that came with it introduces a regression that should be fixed: it ignores an already cached `FormData`.

## Findings

### [High] `c.req.formData()` followed by `c.req.parseBody()` now fails or returns attacker-shaped fields

**File:** `src/utils/body.ts:125-131`

**What changed.** `parseFormData` used to call `request.formData()`. On a `HonoRequest`, that returned the cached `bodyCache.formData` if there was one. It now always calls `request.arrayBuffer()`, re-parses the result with the original `Content-Type` header, and overwrites `bodyCache.formData`.

**Trace.** If `c.req.formData()` ran first, only `bodyCache.formData` is set. `HonoRequest.#cachedBody('arrayBuffer')` (`src/request.ts:228-235`) therefore builds the buffer with `new Response(formData).arrayBuffer()`. That is always a multipart encoding with a new boundary. It no longer matches the request's `Content-Type`:

- **Multipart request:** the header still names the old boundary, so `parseBody()` throws `TypeError: Failed to parse body as FormData`. The rejected promise replaces the good cached `FormData`, so later `c.req.formData()` calls throw too.
- **Urlencoded request:** the multipart text is parsed as urlencoded. There is no error. `parseBody()` returns one junk key made of multipart headers, and later `c.req.formData()` calls return the same junk.
- **Field injection:** in the urlencoded case, field values are re-read as form syntax, so `&` and `=` inside a value create new fields. I reproduced this with a middleware that calls `c.req.formData()` and returns 403 if a `role` field is present, followed by a handler that calls `c.req.parseBody()`. Posting the single field `comment=x&role=admin&z=` (percent-encoded on the wire) passes the guard. The handler then sees `body.role === "admin"`. The merge-base returns `role: null`.

**Reach.** This needs application code that reads `c.req.formData()` before `parseBody()`, for example a CSRF-token or logging middleware. A `validator('form')` in between does not help. It reuses the good cache, but a later `parseBody()` in the handler still breaks in the same way. All of these orderings work at the merge-base. I compared both revisions under Node 24.

**Possible fix.** When `request` is a `HonoRequest` and `bodyCache.formData` exists, await and use it, as `validator.ts:115-116` does. Only read the bytes when there is no cached `FormData`. A regression test for `formData()` then `parseBody()`, in both encodings, would cover this.

### [Low] `c.req.text()` followed by `parseBody()` now silently corrupts binary uploads

**File:** `src/utils/body.ts:126-127`

`parseBody()` now takes its bytes from `c.req.arrayBuffer()`. After `c.req.text()` (or `c.req.json()`), those bytes are a UTF-8 re-encoding of the decoded string, so non-UTF-8 bytes are lost. I posted a multipart file containing `ff fe 00 80`, read `c.req.text()`, then called `parseBody()`. The file came back as `ef bf bd ef bf bd 00 ef bf bd` with no error. At the merge-base the same sequence threw a `Content-Type was not one of ...` error.

The urlencoded form of this ordering now works, which is an improvement. `validator('form')` already has the same limitation for multipart. The new part is that `parseBody()` turns a loud failure into stored corrupt files. The fix for the High finding does not cover this case, because no `FormData` is cached here.

## Checked, with nothing to report

- **Validator regexes:** the added `/i` flag only widens case matching. I found no validation or CSRF bypass from it.
- **`bufferToFormData`:** it lowercases only the media type, so the boundary keeps its case.
- **Other orderings:** calling `parseBody()` twice, then `formData()` and `text()`, works on the new code.
- **Tests:** `body`, `buffer`, `validator`, `request` and `method-override` tests pass (155 passed, 1 skipped). None of them reads `formData()` before `parseBody()`.
- **Not run:** the Deno, Bun, Workers, Lambda and other runtime suites.
