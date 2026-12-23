# Thermo nuclear review: graphql-js#1582

Range: `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11..7e39a122eea9292eeffa6905ffdf8a60c5161cfd`

There is one actionable finding, a loss of test coverage. I found no runtime breakage, security issue, developer-experience regression or feature-gate leak in this diff. The only non-test change is a type annotation.

## Findings

### [Low] The "no stack" test now passes an error that has a stack

**File:** `src/error/__tests__/GraphQLError-test.js`, lines 57-64

The test `creates new stack if original error has no stack` used to pass `{ message: 'original' }`, which has no `stack`. To satisfy Flow, it now passes `new Error('original')`, which does have one. `GraphQLError` therefore takes the `if (originalError && originalError.stack)` branch (`src/error/GraphQLError.js:195`) and copies the original stack. The fallback that creates a new stack for a stackless original error is no longer exercised with an original error, and the test now covers the same path as `uses the stack of an original error`. Its assertions (`e.stack` is a string, `e.originalError` is `original`) pass either way.

I checked this in a scratch copy by changing the condition to `if (originalError)`, which leaves `e.stack` undefined for a stackless original error. The merge-base version of the test fails (`expected undefined to be a string`), while the head version still passes. A future regression in this fallback would go unnoticed by this test.

A fix is to keep the input stackless and type-correct, for example by clearing `stack` on the `new Error('original')` before passing it in.

## Checked, with nothing to report

- **`nodes` now accepts `null` (`src/error/GraphQLError.js:25`).** This only widens the declared constructor type, and the runtime already treats `null` like an omitted value. The implementation's own annotation at line 94 was not widened to match. I saw no failure that follows from that.
- **Changed positions and locations.** The new expected values match the shared `dedent` source: `field` is at offset 4, line 2, column 3, and offset 6 is column 5.
- **Test execution.** The `GraphQLError`, `locatedError`, `printError` and `inspect` test files pass at head (27 tests).
- **Not run.** `flow check` was outside the execution allowance, so I have not verified that the newly `@flow strict` test files type-check.
