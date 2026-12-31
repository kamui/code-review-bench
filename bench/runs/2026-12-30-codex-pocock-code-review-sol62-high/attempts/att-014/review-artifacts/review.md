## Standards

- **Documented requirement** — `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:637` adds `stringifyArguments` without adding tests. `.github/CONTRIBUTING.md:53` says “If you've added code, add tests.” The 46 focused tests pass, but they miss a change in how this rule handles duplicate arguments. The old comparison matched both occurrences of `f(a: 1, a: 1)` to the first argument of `f(a: 1, a: 2)`. The new comparison reports a conflict. Add a regression test for that pair to document the intended diagnostic.

- **Documented preference (judgment call)** — `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:643` introduces `args.map((argNode) => …)`. The coding style guide in `.github/CONTRIBUTING.md` says “Avd abbr wrds.” Consider `argumentNode` to match `fieldNode` and make the mapping easier to read. Existing tests also use “args”, so this carries little weight.

No baseline smells stood out.

## Spec

no spec available

**Summary** — Standards: 2 findings, most significant is missing regression coverage for duplicate arguments. Spec: 0 findings, review skipped.
