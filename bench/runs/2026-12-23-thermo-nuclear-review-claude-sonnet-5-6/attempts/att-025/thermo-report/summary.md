# Thermo-nuclear review: `9728702..5226d416` (Content-Type case normalization)

The case-insensitive matching itself held up in what I traced and tested. The problem is the second change: `parseBody()` now reads `arrayBuffer()` and re-parses, instead of going through the cached `formData()`. That introduces two regressions, both confirmed by running the same script against base and head.

## 1. High: `parseBody()` after `c.req.formData()` fails or silently returns garbage, and corrupts the cache

**Location:** `src/utils/body.ts:125-131`, interacting with `src/request.ts:228-235`

`parseFormData()` never checks `request.bodyCache.formData`. It calls `request.arrayBuffer()` directly. If something earlier in the request called `c.req.formData()` (for example, a middleware reading a token field), the cache holds only `formData`. `#cachedBody('arrayBuffer')` then builds the bytes with `new Response(formData).arrayBuffer()`. That re-serializes the data as multipart with a **new** boundary. `parseBody()` parses those bytes using the request's **original** `Content-Type` header, which no longer matches them.

It then writes the broken result back over `bodyCache.formData` (line 130), so later `c.req.formData()` calls are affected too.

Observed for `formData()`, then `parseBody()`, then `formData()`:

| Request type | Base | Head |
| --- | --- | --- |
| urlencoded | `{"foo":"bar"}` all three times | `parseBody()` returns **200** with a junk key, `{"------formdata-undici-…\r\nContent-Disposition: form-data; name": "\"foo\"\r\n\r\nbar\r\n…"}`. The next `formData()` returns the same junk. |
| multipart | `{"foo":"bar"}` all three times | `parseBody()` throws `Failed to parse body as FormData.` (a 500 if uncaught). The next `formData()`, which had worked, now throws too. |

This affects ordinary lower-case `Content-Type` requests, not just the mixed-case ones the PR targets. The urlencoded case is the worse one: there is no error, and the handler simply sees every expected field as missing.

**Suggested fix:** in `parseFormData()`, when `request` is a `HonoRequest` and `bodyCache.formData` already exists, await and use it. Only read `arrayBuffer()` when it doesn't. Add a test for `formData()` followed by `parseBody()`, for both encodings.

## 2. Low: `c.req.formData()` running concurrently with `c.req.parseBody()` now rejects

**Location:** `src/utils/body.ts:126-131`

At base, `parseBody()` set `bodyCache.formData` synchronously, so a concurrent `formData()` call shared the same promise. At head, `bodyCache.formData` is only set after `await request.arrayBuffer()` finishes. During that gap the cache holds only `arrayBuffer`. `formData()` therefore runs `new Response(arrayBuffer).formData()`, which has no `Content-Type`.

`Promise.all([c.req.parseBody(), c.req.formData()])` returns the data twice at base. At head the second promise rejects with `Content-Type was not one of "multipart/form-data" or "application/x-www-form-urlencoded".` This happens for both encodings. It needs the two calls to overlap, so it should be rare.

**Suggested fix:** start `const buf = request.arrayBuffer()` first, then immediately assign `bodyCache.formData = buf.then((b) => bufferToFormData(b, contentType))`, with no `await` in between. This keeps `arrayBuffer` as the first cache key and closes the gap.

## Checked, no finding

- **`validator('form')` followed by `parseBody()`:** still works for both encodings, because the validator caches `arrayBuffer` before `formData`.
- **Repeated `parseBody()` calls:** still work.
- **Exact media-type match in `parseBody()`:** a comma-joined duplicate header (`application/x-www-form-urlencoded, application/x-www-form-urlencoded`) parsed at base and now returns `{}`. This only happens with malformed requests, so I am not counting it as a finding.
- **CSRF middleware:** its content-type check was already case-insensitive, so the validator accepting mixed case does not open a gap there.
- **Tests:** the body, buffer, validator, request, method-override, CSRF and body-limit tests pass at head (197 passed, 1 skipped). None of them covers either sequence above. I did not run the Deno, Bun, Workers or Lambda runtime suites.
