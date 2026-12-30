## Standards

No hard violations of the documented standards found.

**Judgment call — Duplicated Code** ([src/utils/body.ts:125](src/utils/body.ts#L125)): `const headers = request instanceof HonoRequest ? request.raw.headers : request.headers` repeats the selection at line 101. Both sites must stay in sync. Pass the already-resolved headers or content type into `parseFormData`, or share a helper.

**Judgment call — Duplicated Code** ([src/utils/body.test.ts:60-65](src/utils/body.test.ts#L60-L65); [src/validator/validator.test.ts:312-320](src/validator/validator.test.ts#L312-L320)): Both tests construct a multipart request and replace the media type while preserving its boundary. A shared fixture could keep the setups aligned, though their different test contexts may make local duplication preferable.

## Spec

**[P2] Reuse cached FormData before reserializing the body** ([src/utils/body.ts:126-127](src/utils/body.ts#L126-L127)): If middleware calls `c.req.formData()` before `c.req.parseBody()` on a multipart request, `arrayBuffer()` serializes the cached `FormData` with a new boundary, but `bufferToFormData` receives the original Content-Type boundary. Parsing then fails instead of returning the form fields; URL-encoded forms can also be misparsed after this sequence. The issue requires multipart handling while “preserving multipart boundary behavior.” Reuse cached `FormData` when present, and add coverage for `formData()` followed by `parseBody()`.

Focused tests could not run: the Vitest command failed because `mise` could not create its state directory on the read-only filesystem.

Standards: 2 findings, both judgment calls; Spec: 1 finding, worst P2.
