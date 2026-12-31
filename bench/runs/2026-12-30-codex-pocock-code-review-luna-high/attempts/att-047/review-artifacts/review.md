## Standards

- **Low — Add tests for the changed argument comparison** (`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:637`). The diff changes the implementation of field argument comparison but adds no tests. `.github/CONTRIBUTING.md` says, “If you've added code, add tests.” Add or update a focused test that exercises the new `stringifyArguments` path.

## Spec

No spec available. The packet includes no originating issue text or explicit PR requirements, and no matching local spec was found.

Summary: Standards: 1 finding (worst: low, missing test coverage); Spec: 0 findings (no spec available).
