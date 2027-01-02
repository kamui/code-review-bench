## Standards

No documented-standard hard violations. The test file is in `packages/tests` and uses the `issue-NNNN` regression naming that CONTRIBUTING.md › Testing describes. No docs update is needed because `Overwrite` is `@internal`. CONTRIBUTING.md has no commit-message rule, so the `wip`/`nah`/`revert` history is not a finding. The four items below are baseline smells or soft PR-checklist points, all judgement calls.

1. **Kind**: Judgement call
   **Smell/standard**: `.github/pull_request_template.md` › checklist item "I have added or updated the tests related to the changes made" (soft; the test exists but is incomplete)
   **Location**: `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13`
   **Quote**: `voidWithMiddleware: t.procedure.use((opts) => opts.next()).query(() => { // .. }),`
   **Finding**: The `voidWithMiddleware` procedure is defined, but no assertion in the `test` block (lines 25–39) checks its input or output types. The void-output middleware case is one of the `Overwrite` paths this change alters, so it is left unverified.
   **Suggested fix**: Add `expectTypeOf` assertions for `AppRouterInputs['voidWithMiddleware']` and `AppRouterOutputs['voidWithMiddleware']`, or remove the procedure.

2. **Kind**: Judgement call
   **Smell/standard**: Mysterious Name
   **Location**: `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:25`
   **Quote**: `test('string', async () => {`
   **Finding**: The test title says only the input type. The block actually checks that inference survives `.use()` middleware (`strWithMiddleware`), which the title does not reveal.
   **Suggested fix**: Rename the test to describe the behaviour, e.g. `'preserves input and output types through middleware'`.

3. **Kind**: Judgement call
   **Smell/standard**: Speculative Generality (unreachable fallback arms)
   **Location**: `packages/server/src/core/internals/utils.ts:29` (and `:24`)
   **Quote**: `: TWith extends any ? TWith : never` (L21–24) and `? TWith extends any ? // Same as above ... TWith : TType` (L26–29)
   **Finding**: `TWith extends any` distributes over `TWith`, so it is true for every non-`never` member. The `: never` on L24 and the `: TType` on L29 can never be selected. Only the distributive wrapper is doing work, and the fallbacks read as hedges for cases that cannot happen.
   **Suggested fix**: Drop the unreachable `: TType` and `: never` arms, keeping only the `extends` checks needed for union distribution.

4. **Kind**: Judgement call
   **Smell/standard**: Duplicated Code
   **Location**: `packages/server/src/core/internals/utils.ts:21`
   **Quote**: `: TWith extends any` / `? // TWith is not an object but some non-never type, so fully overwrite TType` / `TWith` (L21–23), and `? TWith extends any` / `? // Same as above: just overwrite TType with TWith` / `TWith` (L26–28)
   **Finding**: Both outer branches repeat the same "distribute over `TWith`, return `TWith`" shape, and the second comment says "Same as above". The branches differ only in the `TType` check that selects them.
   **Suggested fix**: Hoist the shared `TWith` arm so it is written once, e.g. `TType extends object ? (TWith extends object ? merged : TWith) : TWith`, with the distribution kept.

Standards summary: 4 findings (0 hard, 4 judgement call); worst: void-output middleware case is defined but not asserted in the regression test

## Spec

No spec available. The packet lists no originating issue, no commit message references one, and the PR body is the unfilled template. The Spec axis was skipped.

Spec summary: skipped (no spec available).

---

**Overall summary**: Standards: 4 findings (0 hard, 4 judgement call); worst: void-output middleware case is defined but not asserted in the regression test. Spec: skipped (no spec available).
