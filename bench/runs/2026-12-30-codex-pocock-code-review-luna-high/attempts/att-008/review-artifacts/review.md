## Standards

No documented-standard violations found.

**Judgement-call smell — Duplicated Code** (`src/utils/body.ts:104`, `src/utils/buffer.ts:113`, `src/validator/validator.ts:24-26`): the change implements case-insensitive media-type handling in three separate places: `contentType?.split(';')[0].trim().toLowerCase()`, lowercasing the prefix before `;`, and three case-insensitive regexes. These approaches cover distinct parsing details, but the shared case-normalization behavior could drift; a common helper could centralize it.

## Spec

No findings. The change makes `parseBody` and validator matching case-insensitive for the media type, keeps multipart boundary text intact, and adds regression coverage for the requested JSON, URL-encoded, and multipart cases.

Summary: Standards: 1 finding (worst: possible Duplicated Code); Spec: 0 findings.
