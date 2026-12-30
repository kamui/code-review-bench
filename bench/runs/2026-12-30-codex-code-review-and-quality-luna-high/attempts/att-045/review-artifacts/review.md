## Review: honojs/hono#5067 — normalize Content-Type media type matching

Reviewed ref: `review-head` at `5226d4165d48643586152614cbd07422a0ab7a22`. The checkout was clean before and after review.

### Context

The change makes supported JSON and form media types match without regard to case. Form parsing lowercases only the media type and preserves parameters, including multipart boundaries. The diff is focused on the parsing paths and adds regression coverage for mixed-case JSON, urlencoded, and multipart requests.

### Correctness

No findings. The parser now compares the trimmed media type, and the buffer helper normalizes only the media type before handing the original parameters to `Response.formData()`. Validator regexes use case-insensitive matching while still constraining the supported media types. The new tests exercise the reported cases, including a multipart boundary with mixed-case characters.

### Readability & Simplicity

No findings. The changes use the existing parsing helpers and preserve the surrounding control flow. The `parseBody()` path caches its form-data promise on `HonoRequest`, allowing later `c.req.formData()` calls to reuse the parsed body after the raw request has been read.

### Architecture

No findings. The media-type handling stays in the existing body and validator layers, and no dependency or new abstraction is introduced.

### Security

No findings. Matching remains restricted to the same supported media types; parameter values are not lowercased or otherwise rewritten.

### Performance

No findings. The form path reads the request body once and caches parsed form data. No material new hot-path cost is evident.

### Verification

- `git diff --check main...review-head` passed.
- Focused Vitest execution was attempted for `src/utils/body.test.ts`, `src/utils/buffer.test.ts`, `src/validator/validator.test.ts`, and `src/request.test.ts`, but did not start. The launcher invoked mise, which attempted to create state or install directories under read-only paths. Tests therefore remain unverified in this run.
- The condition-inversion experiment was not performed because the task permits it only when testing a disposable copy is explicitly allowed; that permission is not present.
- No issues were identified as regressions or as pre-existing defects in the reviewed paths.

### Verdict

**Approve.** Merge recommendation: **merge**. The change addresses the reported case-sensitivity bug, preserves multipart boundary parameters, and includes targeted regression tests. The verification limitation is that the focused tests could not be launched in this environment.
