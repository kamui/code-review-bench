# Thermo-nuclear review: graphql/graphql-js#1582

Range: `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11..7e39a122eea9292eeffa6905ffdf8a60c5161cfd`

The branch has one actionable finding, at low priority. It is a loss of test coverage. I found no runtime regression, breaking change, security issue, devex break or feature-gate leak.

## Findings

### The "original error has no stack" test no longer uses an error without a stack

**Priority:** Low (test regression; shipped behavior is unchanged). **Location:** `src/error/__tests__/GraphQLError-test.js`, lines 57-64, with the cause on line 58.

To satisfy Flow, the fixture changed from `{ message: 'original' }` to `new Error('original')`. A real `Error` has a `stack`, so the constructor now takes the `if (originalError && originalError.stack)` branch at `src/error/GraphQLError.js:195` and copies the original stack. It never reaches the "create a new stack" fallback that the test is named for. The test still passes because it only asserts that `e.stack` is a string, which the copied stack satisfies. It now repeats the preceding "uses the stack of an original error" case with a weaker assertion.

I confirmed this by mutation in a scratch copy, reducing the guard to `if (originalError)`. The base version of the test file fails with `expected undefined to be a string`; the version in this PR passes all 13 tests. No other test in the repository reads the `stack` of an error built from a stackless original.

The failure this lets through: if someone drops the `.stack` check, a `GraphQLError` wrapping an original without a stack would have `stack === undefined`, and the suite would stay green. To fix it, keep the stackless fixture and cast it for Flow, for example `const original: any = { message: 'original' };`, as this PR already does in `locatedError-test.js`. Alternatively, create an `Error` and set its `stack` to `undefined` through an `any` cast.

## What else was checked

- **Constructor type.** Adding `null` to `nodes` in the `declare class` only widens the accepted input. The implementation already turns any falsy `nodes` into `undefined`, so `null` is safe at runtime. The annotation on the function implementation still omits `null`, but it is erased at build time and has no runtime effect.
- **Shared fixtures in `GraphQLError-test.js`.** The source, AST and nodes are now module-level. Neither the constructor nor the tests mutate them, so no state leaks between tests. The new offsets and line/column values match the dedented source.
- **`printError-test.js`.** The renamed variables and `invariant` guards still pass the same field type nodes to `GraphQLError`.
- **`locatedError-test.js` and `inspect-test.js`.** The changes are annotations and a Flow suppression only; the assertions are the same.

## Verification

The four changed test files pass at the head (27 tests). I did not run Flow or ESLint, so the claim that the newly enabled `@flow strict` files type-check is not independently verified here.
