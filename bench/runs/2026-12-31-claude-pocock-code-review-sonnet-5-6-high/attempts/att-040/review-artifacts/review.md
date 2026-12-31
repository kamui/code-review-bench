# Code review: `main...review-head` (5226d416, honojs/hono#5067)

Spec source: issue honojs/hono#5060, as included in the pull-request packet. The line numbers are from the head version.

## Standards

Sources: `docs/CONTRIBUTING.md`, `.editorconfig`, `.prettierrc`, `eslint.config.mjs`, `.github/pull_request_template.md`, plus the smell baseline.

No hard violations of the documented standards. Tests were added and no public API needs new TSDoc. Formatting and lint were skipped because tooling enforces them, and this reader did not run them or the tests. The three smells below are judgement calls. The reader also reported a regression that falls outside its axis.

### S1. Possible Duplicated Code / Shotgun Surgery (medium, judgement call): `src/utils/body.ts:104`

The single rule "media types are case-insensitive" is now written three different ways:
- `contentType?.split(';')[0].trim().toLowerCase()` in `body.ts`
- `contentType.replace(/^[^;]+/, (mediaType) => mediaType.toLowerCase())` in `src/utils/buffer.ts:113`
- `/i` flags on three regexes in `src/validator/validator.ts:24`

**Why it matters:** each place has to be found and kept in step separately, and one was missed. `src/middleware/method-override/index.ts:74` (and the urlencoded check at line 92) still uses a case-sensitive `contentType?.startsWith(...)`. That file is outside the diff, so mixed-case form requests still skip the method override.

**Fix:** add one small media-type helper and use it in `body.ts`, `buffer.ts` and `method-override`.

### S2. Possible Duplicated Code (low to medium, judgement call): `src/utils/body.ts:125`

`parseFormData` repeats `request instanceof HonoRequest ? request.raw.headers : request.headers` from line 101. It also repeats the validator's sequence of `arrayBuffer()`, then `bufferToFormData`, then writing `bodyCache.formData` (`src/validator/validator.ts:119-121`).

**Why it matters:** the two copies already differ. The validator checks `bodyCache.formData` first and caches the resolved value; the new code skips the check and caches the promise.

**Fix:** pass `contentType` into `parseFormData`, and move "read and cache the form data" into one shared function.

### S3. Possible Feature Envy (medium, judgement call): `src/utils/body.ts:128`

The code is `request.bodyCache.formData = formDataPromise as unknown as FormData`.

**Why it matters:** a utility is now managing `HonoRequest`'s cache itself, and needs a double cast to store a promise where `BodyCache` declares a `FormData`. That bypasses the cache check `HonoRequest` already does, which leads to the bug in S4.

**Fix:** let `HonoRequest` own the lookup and the caching, for example through a method that returns cached form data or parses and caches it.

### S4. Outside the Standards axis, but serious: regression, reproduced: `src/utils/body.ts:126`

**Trigger:** calling `await c.req.formData()` and then `await c.req.parseBody()` on a multipart request now throws `TypeError: Failed to parse body as FormData.`

**Cause:** `arrayBuffer()` rebuilds the body from the cached `FormData` with a new boundary, but line 127 parses it with the original `Content-Type` header.

**Before the change:** `main` called `request.formData()`, which returned the cached value. This reader confirmed the failure on `review-head` with a scratch script but did not run it on `main` (the Spec reader did, see P1).

**Fix:** return `bodyCache.formData` when it is already set, before reading the `arrayBuffer`, and add a test for this call order.

## Spec

The requested case-insensitive matching is implemented. No requirements are missing or partial: `parseBody()`, `validator('json')` and `validator('form')` accept mixed-case media types, multipart boundaries stay intact, and all three suggested tests are present. The `body`, `buffer`, `validator`, `request` and `method-override` tests gave 155 passed and 1 skipped; none of them covers P1.

### P1. Implemented but wrong (high): `c.req.parseBody()` now breaks after `c.req.formData()`, `src/utils/body.ts:125-132`

**Spec:** "Parameter values such as multipart boundaries should remain intact." Also "Avoid lowercasing parameter values that may be case-sensitive". The change is meant to widen matching without breaking body parsing.

**What happens:** the new code always calls `request.arrayBuffer()`. If only `bodyCache.formData` exists, `HonoRequest` rebuilds the bytes with `new Response(formData).arrayBuffer()`. Those bytes are multipart with a new boundary, but they are parsed using the original request's `Content-Type`.

**Why it matters:** this affects ordinary lowercase requests, such as a middleware that reads `formData()` before a handler calls `parseBody()`.
- Multipart requests throw `Failed to parse body as FormData.` (500 in the probe).
- Urlencoded requests return 200 with **silently corrupted data**: one garbage key holding the multipart text.

**Verified by running:** both cases return `{"message":"hello"}` on `main` and fail on `review-head`.

**Fix:** restore `await (request as Request).formData()`. If the manual parsing is needed, reuse `request.bodyCache.formData` when it exists, as `validator.ts:115` does. Either way, add a test for `formData()` followed by `parseBody()` for both media types.

### P2. Implemented but wrong (low): exact matching rejects a header that used to parse, `src/utils/body.ts:104`

**Spec:** "Supported media type matching should be case-insensitive for the media type portion." Only case handling was meant to change.

**What happens:** `startsWith` became `===` on the part before `;`. A repeated header joined as `application/x-www-form-urlencoded, application/x-www-form-urlencoded` returned `{"a":"1"}` on `main` and now returns `{}` (verified by running).

**Why it matters:** it is an edge case, but the body is dropped silently. The spec's own suggestion (lowercase the part before `;`) leads to this shape, so it may be an acceptable trade-off.

**Fix:** keep the previous prefix matching on a lowercased value (`mediaType?.startsWith(...)`), or accept the stricter rule on purpose.

### P3. Behaviour not asked for (medium): `parseBody` was moved off the platform `formData()` parser, `src/utils/body.ts:125`

**Spec:** "Normalize or parse the media type portion before matching". It asks only for a change to matching, and notes that the platform `Request` already parses these values.

**What changed beyond that:**
- `parseBody` now reads an `ArrayBuffer`, re-parses it through `bufferToFormData` and writes `bodyCache.formData` itself.
- A plain `Request` or wrapper that overrides only `formData()` is no longer honoured. The existing dot-notation test had its `formData` mock removed to suit this.
- `text()` followed by `parseBody()` now succeeds where it threw on `main` (verified by running).

**Why it matters:** this refactor causes P1.

**Is it needed?** On Node 24.21.0, native `formData()` already accepts both `Application/X-WWW-Form-Urlencoded` and `Multipart/Form-Data` (verified by running). Bun, Deno and workerd were not tested, so it may matter there. The same applies to the lowercasing added in `src/utils/buffer.ts:112`, which is small and harmless.

**Fix:** revert `parseFormData` to the native call, unless a specific runtime needs the workaround. If one does, say so in a comment and apply the fix for P1.

### Note. Outside the spec, not counted as a finding: `src/middleware/method-override/index.ts:74`

Found by reading only: lines 74 and 92 still use case-sensitive `startsWith`, so mixed-case requests skip method override. The issue names only `parseBody()` and `validator()`, so this could be a follow-up.

---

**Summary:** Standards has 3 judgement-call smells and no hard violations, plus 1 out-of-axis regression (S4), which is its worst issue. Spec has 3 findings, the worst being that `parseBody()` after `formData()` now fails or returns corrupted data (P1).
