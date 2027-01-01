## Standards

**Documented-standard violations: none found.**

What I checked against the docs:
- **CONTRIBUTING.md, Testing:** the new test lives in `packages/tests/server/regression/`, which is where the guide says tests go. Its `issue-5020-…` name matches sibling files.
- **PR template checklist:** the diff adds a test, which the checklist asks for. Docs are not required for an `@internal` type change.
- **Linter/formatter config:** skipped as instructed. The `issue-\d+-` filename exemption and the `// ^?` hover markers are not reported. `// ^?` markers already appear in `packages/tests/server/initTRPC.test.ts`, so they are an established convention.
- **Changesets:** `.changeset/` exists, but neither CONTRIBUTING.md nor the PR template mentions it, so I cite no rule for it.

**Baseline smells (all judgement calls):**

1. **Speculative Generality (no-op conditional)**
   - File: `packages/server/src/core/internals/utils.ts`, line 21 (and line 26)
   - Hunk: `: TWith extends any ? // TWith is not an object but some non-never type, so fully overwrite TType TWith : never` and `? TWith extends any ? // Same as above: just overwrite TType with TWith TWith : TType`
   - Why: `TWith` is a naked type parameter, so `TWith extends any ? TWith : X` distributes and yields `TWith` for every member. The `extends any` wrapper does nothing, and the `never` case comes from distribution, not from the branch. Both sites repeat the same shape.
   - Fix: replace both wrappers with plain `TWith`, then confirm with the existing type tests.

2. **Speculative Generality (unused fixture)**
   - File: `packages/tests/server/regression/issue-5020-inference-middleware.test.ts`, lines 13–17
   - Hunk: `voidWithMiddleware: t.procedure .use((opts) => opts.next()) .query(() => { // .. }),`
   - Why: the procedure is defined but no assertion reads `AppRouterInputs['voidWithMiddleware']` or its outputs. The name suggests a void-output case is under test, but nothing tests it.
   - Fix: add the missing assertions or delete the procedure.

3. **Mysterious Name**
   - File: `packages/tests/server/regression/issue-5020-inference-middleware.test.ts`, line 25
   - Hunk: `test('string', async () => {`
   - Why: the title does not say what is asserted. The test checks that middleware keeps the string input and output types.
   - Fix: rename it to something like `'middleware preserves string input and output types'`.

No Duplicated Code, Feature Envy, Data Clumps, Primitive Obsession, Repeated Switches, Shotgun Surgery, Divergent Change, Message Chains, Middle Man, or Refused Bequest in this diff.

## Spec

No spec available. The pull request carries no originating issue (no closing reference in the body, and the body is the unfilled template), and no matching spec file was found. The Spec reader was skipped.

## Summary

- Standards: 3 findings (0 hard violations, 3 judgement calls). Worst within the axis: the no-op `extends any` conditional in `utils.ts` (finding 1).
- Spec: skipped, no spec available.
