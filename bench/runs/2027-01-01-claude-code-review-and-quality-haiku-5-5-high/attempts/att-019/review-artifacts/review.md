# Code review: graphql/graphql-js#1582 — "Enable Flow typings on errors tests + Fix typing for Error constructor"

**Reviewed ref:** `review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd` (matches the packet head). Checkout clean (`git status --short` empty). Range `main...review-head`, merge-base `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11`. 5 files, +48 / −47, one commit. Pull request state per packet: MERGED.

## Context

The PR body is empty and there is no linked issue. Intent is inferred from the commit title: add `@flow strict` to the error and inspect tests, and widen the `GraphQLError` constructor's `nodes` type to accept `null`. To satisfy Flow, the fixtures were reworked (shared `dedent` sources, `invariant` narrowing, `new Error` instead of a plain object, `any` casts).

## Axis summary

- **Correctness:** The production change is type-only (`src/error/GraphQLError.js:25` adds `| null`). Runtime already accepted `null`. One test lost coverage (finding 1).
- **Readability:** The test rewrites are clearer. Fixture offsets changed, which is correct but unexplained (finding 4).
- **Architecture:** No structural change. Fits the existing test layout.
- **Security:** No surface touched.
- **Performance:** No runtime change.

## Findings

Required: `src/error/__tests__/GraphQLError-test.js:57` — The test "creates new stack if original error has no stack" no longer exercises the no-stack path. Before, it passed `{ message: 'original' }`, which has no `.stack`, so `GraphQLError` took the `Error.captureStackTrace` fallback (`src/error/GraphQLError.js:195-206`). The PR replaced it with `new Error('original')`, which always has a stack, so the first branch is always taken. No other test in `src/` reaches the fallback: a search for `stack` in the other test files returns nothing. The test name is now false and the branch is uncovered. The test still passes because it only asserts `typeof e.stack === 'string'`, which both paths satisfy. Suggested fix: restore a stackless original, e.g. `const original: any = { message: 'original' };`. This is the same kind of cast the PR already uses in `locatedError-test.js`. If the plain object was replaced only because Flow rejected it as `?Error`, the cast resolves that too.

Nit: `src/jsutils/__tests__/inspect-test.js:31` — `// $FlowFixMe` suppresses an unstated Flow error on `inspect('"')`. Suppressions without a reason hide the real type gap. Either fix the `inspect` typing or name the error being suppressed in the comment.

Optional: `src/error/__tests__/locatedError-test.js:29` (and `:41`) — `const e: any = new Error(...)` is a type escape hatch. It is reasonable for deliberately malformed error-like fixtures. Consider typing it with an explicit shape instead, such as `Error & { locations: ...; path: ... }`, if that stays readable.

Nit: PR description and commit message (no file) — The PR body is empty and the commit has no body. The change rewrites expected values in `GraphQLError-test.js` (`positions` `[8]`→`[4]`, `locations` `{line:2,column:7}`→`{line:2,column:3}`, and the serialized `line` `1`→`2`) by changing fixture text. The new values are correct (the tests pass), but a reader of history cannot tell why they moved. A short body would fix this.

## Pre-existing vs regression

- The no-stack fallback in `GraphQLError.js` is pre-existing code. Nothing in the changed lines is a pre-existing bug.
- The loss of coverage in finding 1 is a regression introduced by this change.

## Verification

- Ran `./node_modules/.bin/mocha --require @babel/register --require @babel/polyfill` on the four affected test files in the clone: `GraphQLError-test.js`, `locatedError-test.js`, `printError-test.js`, `inspect-test.js`. Result: 27 passing, 0 failing.
- Not run: the full test suite, and the Flow check. The Flow check is the change's stated purpose, so it is a limitation of this review.
- Not performed: the condition-inversion (mutation) experiment. The task did not explicitly permit testing a disposable copy in the work directory, and the clone must not be modified. The coverage gap in finding 1 was established by reading `GraphQLError.js:195` and by searching the test files for `stack`, not by mutation.

## Questions for the author

- Was `{ message: 'original' }` replaced with `new Error('original')` because Flow rejected it? If so, is the cast fix in finding 1 acceptable to you?
- What Flow error does the `// $FlowFixMe` in `inspect-test.js:31` suppress, and is it a gap in `inspect`'s type?

## Merge recommendation

**Approve with one required follow-up.** The change improves type coverage, the production diff is a type-only one-liner, and all 27 affected tests pass. The one required item is the coverage regression in finding 1. The PR is already merged, so treat it as a small fix-forward rather than a blocker on the shipped behavior.
