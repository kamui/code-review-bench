Media-type matching is right (`Application/JSON`, `Multipart/Form-Data` and the urlencoded variant all parse; focused tests pass). The trouble is the new buffer path in `parseFormData`.

`src/utils/body.ts:L126-127`: 🔴 bug: `c.req.formData()` then `c.req.parseBody()` regresses. With only `bodyCache.formData` cached, `arrayBuffer()` re-serializes the `FormData` as multipart with a fresh boundary, and `bufferToFormData` parses that against the original `Content-Type`: multipart → `TypeError: Failed to parse body as FormData.` (500), urlencoded → one garbage key (`------formdata-undici-…`). Both returned `{ message: 'hello' }` on `main` (probed on Node 24). Return `request.bodyCache.formData` when set before calling `arrayBuffer()`; add a test for that order.

`src/utils/body.ts:L126-130`: 🟡 risk: for a `HonoRequest`, `parseBody()` now buffers the whole body and keeps it in `bodyCache.arrayBuffer` next to the parsed `FormData` (~2x memory on uploads), and a repeat call re-parses the buffer instead of reusing the cached promise as `main` did. Serve from `bodyCache.formData` first; buffer only on a miss.

`src/utils/body.ts:L126`: ❓ q: which runtime needs the buffer path? Node 24 `Request.formData()` already parses `Multipart/Form-Data` and `Application/X-WWW-Form-Urlencoded`, so the `mediaType` guard at L104-106 alone fixes #5060 there and `request.formData()` could stay.

`src/middleware/method-override/index.ts:L74,L92`: 🔵 nit: outside the diff, still `startsWith` on lower-case literals, so `Application/X-WWW-Form-Urlencoded` with `_method` skips the override while `parseBody()` now parses it. Compare the lower-cased media type here too.
