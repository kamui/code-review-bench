## Standards

- **Documented standards:** No hard violations found. `docs/CONTRIBUTING.md` asks contributors to ensure `bun run test` passes; this review did not establish whether that requirement is met.
- **Judgement call — Duplicated Code:** [src/utils/body.ts:101](src/utils/body.ts:101) and [src/utils/body.ts:125](src/utils/body.ts:125) repeat the same header-selection logic:
  ```ts
  const headers = request instanceof HonoRequest ? request.raw.headers : request.headers
  ```
  Consider extracting a shared helper.

## Spec

No findings. The diff implements the stated case-insensitive matching for `parseBody` and the JSON and form validators, while preserving multipart boundary parameters.

Summary: Standards: 1 judgement-call finding (Duplicated Code); Spec: 0 findings.
