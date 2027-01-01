# Review: graphql/graphql-js#1582 — Enable Flow typings on errors tests + Fix typing for Error constructor

**Reviewed ref:** `review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd` (clean tree; matches the PR head). Range `main...review-head`, merge-base `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11`. 5 files, +48 / −47.
**PR state:** MERGED (2018-11-21). Reviewed as a merged change.
**Intent:** The PR body is empty. Inferred from the title: flow-type the error test files, and widen the `GraphQLError` declaration so `nodes` accepts `null`.

## Findings

**Required:** `src/error/__tests__/GraphQLError-test.js:58` — The test "creates new stack if original error has no stack" now builds its `original` with `new Error('original')`. V8 gives that object a stack, so the test no longer exercises the no-stack path. The test name is now false, and the check it makes (`e.stack` is a string) passes either way. Before this change the object literal `{ message: 'original' }` had no stack, so this test was the only thing guarding the `originalError && originalError.stack` condition in `GraphQLError`. Dropping the `.stack` check would now survive the suite.
Suggested fix: type the literal as `any`, as this PR already does in `locatedError-test.js`: `const original: any = { message: 'original' };`. This keeps the original intent under `@flow strict`.

**Nit:** `src/error/GraphQLError.js:25` — `| null` was added to `nodes` in the `declare class` only. The implementation signature of `export function GraphQLError` still reads `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void`, so the two declarations now disagree. Runtime is fine, because the body's truthiness checks already treat `null` as absent. Add `| null` to the implementation annotation too, or explain the difference.

**Nit:** `src/jsutils/__tests__/inspect-test.js:31` — A bare `// $FlowFixMe` was added under `@flow strict` with no reason. Under strict mode a suppression can hide a real type error. Add a short reason or restructure the expression so no suppression is needed.

**Optional:** Commit `7e39a122e` has a one-line message and no body. The PR mixes two things: enabling Flow on test files, and a public type change to the `GraphQLError` declaration. Both are small and reasonable together. For future history, the body should say why `null` is now accepted for `nodes`.

## Verification story

- **Checkout:** `git status --short` is empty and `HEAD` is `7e39a122e…`, the PR head.
- **Ran:** `./node_modules/.bin/mocha --require @babel/register --require @babel/polyfill` on the four changed test files (`GraphQLError`, `locatedError`, `printError`, `inspect`). Result: 27 passing, 0 failing.
- **Checked by reading:** The rewritten location expectations are consistent with the dedented fixture `"{\n  field\n}"`. `field` starts at offset 4, line 2 column 3. Offset 6 is line 2 column 5. The `[fieldNode]` and `operationNode` fixtures are module-level and correct.
- **Not run:**
  - The Flow check (`flow`). Only focused mocha runs are permitted here, so the `@flow strict` headers and the `| null` declaration are unverified by the type checker.
  - The full suite.
  - The condition-inversion experiment. The task did not explicitly permit testing a disposable copy, and the clone must not be modified. The Required finding above rests on reading the code, not on an executed mutant.
- **Limitation of the Required finding:** Before the change, dropping `&& originalError.stack` made `e.stack` undefined in the no-stack test, so the mutant was killed. After the change, the mutant passes. A grep of `src/**/*-test.js` shows no other test passes an `originalError` without a stack.

## Pre-existing vs. regression

- **Regression introduced by this change:** the lost no-stack coverage (Required), the declaration mismatch (Nit), and the unexplained suppression (Nit).
- **Pre-existing:** none identified in scope.

## Verdict and merge recommendation

**Request changes (one small required follow-up).** The change improves type coverage and the behavioral edits are correct. Its test rewrites preserve what they assert, and the focused tests pass. But one test now claims a scenario it no longer covers, and that test is the only guard on the no-stack branch. Since the PR is already merged, treat the Required fix as a small follow-up commit. It is not grounds to revert the PR.

No review workers were started; the diff was small enough to review directly.
