Mixed-case guard fix right (`validator` regexes `/i`, `parseBody` `mediaType` check). `parseFormData` rewrite breaks `c.req.formData()` → `c.req.parseBody()` reuse. Probe: main 200, head 500.

`src/utils/body.ts:L126`: 🔴 bug: `parseFormData` now `arrayBuffer()` + `bufferToFormData` instead of `formData()`. After `c.req.formData()` cache hit, `arrayBuffer()` re-serializes FormData with new boundary; original `Content-Type` boundary mismatch → `Failed to parse body as FormData` → 500. Restore `(request as Request).formData()`; mixed-case fix only needs `mediaType` guard at `L104`.

`src/utils/body.ts:L130`: 🟡 risk: `bodyCache.formData` holds Promise cast as `FormData`. Malformed body caches rejected promise; `validator` L115-116 awaits it outside try → raw TypeError, 500 not 400. Drop cache once L126 restored, or cache only resolved value.

`src/utils/body.ts:L126`: ❓ q: why swap `formData()` for `arrayBuffer()`? Not in PR body or #5060 fix. Buffers whole upload in memory, loses streaming. Keep only if needed.

`src/utils/body.test.ts:L84-96`: 🟡 risk: dot test lost `formData` mock; no added test covers `formData()` → `parseBody()` reuse. Add multipart test for that sequence, else L126 regression ships.

`src/utils/buffer.ts:L113`: ❓ q: lowercasing media type here needed? Fetch/undici MIME parse should already be case-insensitive. If so, drop. If not, comment why.
