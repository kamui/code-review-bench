## Standards

- **Documented requirement** — `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:637–649` adds `stringifyArguments` without adding tests. `.github/CONTRIBUTING.md:53` says “If you've added code, add tests.” The old `.find()` could match the same argument twice. Add a regression case for two same-length argument lists where one repeats a name and the other has a different second name.

- **Style judgment** — `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:639–644` uses `const args`, `inputObjectWithArgs`, and `args.map((argNode) => …)`. `.github/CONTRIBUTING.md:75` asks contributors to avoid abbreviated words. `args` carries over from `args1` and `args2`, and `argNode` is new. Consider `argumentNodes`, `argumentObject`, and `argumentNode`.

All 46 existing tests for this rule passed.

## Spec

no spec available

**Summary** — Standards: 2 findings, the most significant being missing regression coverage. Spec: 0 findings, no spec available.
