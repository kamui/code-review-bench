# Review: graphql/graphql-js#1582 — Enable Flow typings on errors tests + Fix typing for Error constructor

**Reviewed ref:** `review-head` = `7e39a122eea9292eeffa6905ffdf8a60c5161cfd` (the PR head). The checkout was clean (`git status --short` empty) and `HEAD` matched the PR head before any probe ran. Range reviewed: `main...review-head` (merge-base `5384d218…`, 5 files, +48 / −47).

**Verdict: Request changes.** One small required fix: a test no longer covers the case its name describes. Otherwise the change improves code health, and it can be approved once that fix lands.

## Context

The change turns Flow on (`@flow strict`) in four error and inspect test files, and widens the declared `GraphQLError` constructor so that `nodes` accepts `null`. The PR body is empty. The commit subject is the only statement of intent. The packet records the PR as already merged; this review is report-only and covers the head as it stands.

## Findings

`src/error/__tests__/GraphQLError-test.js:58` — The test `creates new stack if original error has no stack` now builds its original with `new Error('original')`, which always has a stack. The no-stack branch in `src/error/GraphQLError.js:203-211` (the `Error.captureStackTrace` / fallback path) is no longer exercised by any test. A grep for `stack` across the test files finds no other case that passes a stack-less original. The remaining assertion, `expect(e.stack).to.be.a('string')`, passes on either branch, so the test cannot tell them apart. This is a regression introduced by the change. Restore a stack-less original behind a cast that Flow accepts, for example `const original: any = { message: 'original' };`, which keeps the test's intent.

**Nit:** `src/error/GraphQLError.js:94` — The declared constructor (line 25) now accepts `nodes: null`, but the exported implementation signature still types `nodes` as `ASTNode | void`. The runtime already handles `null` (`nodes ? [nodes] : undefined`), so this is an inconsistency, not a bug. Either add `| null` to the implementation signature as well, or leave a short reason for the asymmetry.

**Nit:** `src/jsutils/__tests__/inspect-test.js:31` — `// $FlowFixMe` was added to silence a Flow error under the newly enabled `@flow strict`. The suppression does not say what is wrong. Consider typing the fixture, or a one-line comment naming the error.

**Nit:** `src/error/__tests__/locatedError-test.js:29` and `:41` — `const e: any = new Error(...)` is used to attach `locations`/`path`/`nodes` to a plain `Error`. That is acceptable in a test. A narrow intersection type such as `Error & { locations: ... }` would keep the type boundary explicit.

**FYI:** The commit combines two things, enabling Flow across test files and fixing the constructor type. Both are small here, so a split is not needed. The commit has no body, so nothing explains the `null` widening or why the expected `positions`/`locations` values changed in the rewritten tests.

## Five-axis summary

- **Correctness:** One required item (the first finding). No runtime defect found. The `null` acceptance is handled by the implementation.
- **Readability & simplicity:** The fixture hoisting and the variable renames read cleanly. Suppressions and `any` are noted above as nits.
- **Architecture:** The declaration and implementation signatures disagree (nit). No new modules or dependencies.
- **Security:** Not applicable. No external data flow.
- **Performance:** Not applicable.

Pre-existing versus regression: the first finding is a regression introduced by this change. The two nits on typing are introduced by the change as well. No pre-existing defect was identified in the touched files.

## Verification

- Focused run: mocha on `GraphQLError-test.js`, `locatedError-test.js`, `printError-test.js` and `inspect-test.js` gives **27 passing, 0 failing**.
- The expected offsets in the rewritten tests were rechecked by hand. The new fixture `"{\n  field\n}"` puts `field` at offset 4, line 2, column 3, which matches the `positions: [4]` and `locations: [{ line: 2, column: 3 }]` assertions.
- **Not run:** the full test suite, the Flow checker and lint. These are outside the focused-test allowance for this review.
- **Condition-inversion experiment: not performed.** The task does not explicitly permit testing a disposable copy in the work directory, so the first finding rests on reading the source and on a grep of the tests, not on a mutation run. That is a limitation of this report.

## Merge recommendation

**Request changes**, narrowly. Fix the first finding by restoring a stack-less original in the no-stack test. The nits and the FYI are optional. Once the first finding is fixed, approve.
