# Thermo-nuclear review: graphql/graphql-js#1582

Range `5384d218..7e39a122` (5 files, +48 / −47).

I found one low-priority problem, a test that no longer exercises the case it is named for. I found no runtime break, security issue, developer-experience regression or feature-gate leak. The only non-test change adds `null` to the declared type of the `nodes` argument of the `GraphQLError` constructor (`src/error/GraphQLError.js:25`). The constructor already handles `null` at runtime, and widening a parameter type does not break existing callers.

## Findings

### [P3 / Low] The "original error has no stack" test now passes an error that has a stack

**File:** `src/error/__tests__/GraphQLError-test.js`, lines 57–64.

The PR changes the fixture in `creates new stack if original error has no stack` from `{ message: 'original' }` to `new Error('original')`, apparently to satisfy the `?Error` parameter type once the file became `@flow strict`. A real `Error` always has a `.stack` here, so the constructor takes the `originalError && originalError.stack` branch (`src/error/GraphQLError.js:195`) and copies the original stack. It no longer creates a new one. The only stack assertion, `expect(e.stack).to.be.a('string')`, is true either way, so the test still passes.

The result is that the fallback for an `originalError` without a stack is no longer tested by this test. I checked this on a scratch copy by changing the condition from `if (originalError && originalError.stack)` to `if (originalError)`, which leaves `stack` undefined for a stackless original error:

- The head version of `GraphQLError-test.js` passed all 13 tests against the broken code.
- The merge-base version failed on this test with `expected undefined to be a string`.

A regression in that fallback would therefore get past this test. To restore the coverage and still type-check, keep an `Error` instance but remove its stack before passing it in, for example `const original: any = new Error('original'); delete original.stack;`. Then assert that `e.stack` is a string.

## Verification

- The four changed test files pass at head with mocha (27 passing).
- I did not run `flow check` or `eslint`, because the run's allowance covers only focused test execution. This review therefore does not confirm that the newly `@flow strict` test files type-check.
