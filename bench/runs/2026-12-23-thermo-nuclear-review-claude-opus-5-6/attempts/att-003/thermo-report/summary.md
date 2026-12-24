# Review: graphql/graphql-js#1582

One actionable finding, low priority. The PR has no runtime, security, build or feature-gate impact: its only non-test edit is a Flow annotation that is erased at compile time.

## Finding

### [Low] "creates new stack if original error has no stack" no longer tests a stack-less original error

**Location:** `src/error/__tests__/GraphQLError-test.js`, line 58 (test at lines 57-64)

The fixture changed from `{ message: 'original' }` to `new Error('original')`. A real `Error` has a populated `stack`, so the constructor now takes the `originalError && originalError.stack` branch at `src/error/GraphQLError.js:195` and copies the original stack. That is the same path the preceding test, "uses the stack of an original error", already covers. The case named in this test's title, an original error that has no stack, is never exercised, and the assertion `expect(e.stack).to.be.a('string')` passes regardless.

**Evidence:** In a scratch copy I weakened the guard to `if (originalError)`, which leaves `e.stack` undefined for stack-less originals. The merge-base version of this test fails on that mutant ("expected undefined to be a string"). The version in this PR passes, and the full suite on the PR head gives the same results with and without the mutation, so no other test catches it.

**Impact:** This is a loss of regression coverage, not a runtime bug: the fallback in `GraphQLError.js` still works today. A later change could break it, leaving `GraphQLError` without a stack trace when it wraps an error-like object with no stack, and CI would stay green.

**Fix:** Keep the stack-less fixture and opt out of typing for that value only, for example `const original: any = { message: 'original' };`. In a scratch copy, that line passes both `flow check` (0 errors) and the test file.

## What I checked

- **Constructor typing.** Adding `null` to `nodes` in the declared class matches the runtime, where every falsy `nodes` value becomes `undefined`. It only widens what callers may pass. The implementation signature at `src/error/GraphQLError.js:94` was not given the same `null`; this has no runtime effect and Flow accepts it.
- **Updated positions and locations.** The new expectations follow from the dedented shared source, and the tests that use it do not mutate the shared source or nodes.
- **Other test edits.** The `printError`, `locatedError` and `inspect` changes keep their original assertions.
- **Tests.** The four changed test files pass (27 tests). The full suite on the PR head has 1547 passes and 2 failures: "Lexer can be JSON.stringified or util.inspected" and "Parser contains location information that only stringifys start/end". Both are in language tests this PR does not touch. I did not run the full suite on the merge-base.
- **Types.** The project's `flow check` reports 0 errors on the PR head. I ran it in a scratch copy, not in the clone.
- **Not run.** ESLint.
