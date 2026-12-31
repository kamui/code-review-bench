## Review: Enable Flow typings on errors tests + Fix typing for Error constructor (graphql/graphql-js#1582)

**Reviewed ref:** `7e39a122eea9292eeffa6905ffdf8a60c5161cfd` (`review-head`), range `main...review-head` from merge-base `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11`. The checkout was clean and on this ref.

**Verdict: Request changes.** There is one small required fix: a test no longer reaches the case its name describes. The packet records the PR as already merged, so the fix would now be a follow-up.

### Context

The PR turns on `@flow strict` in four test files and adapts the tests so they can type-check. It also widens the `nodes` parameter of the `GraphQLError` constructor declaration to accept `null`. The PR body is empty. The diff is 5 files, +48/−47, which is a reasonable size for one change.

### Findings

#### 1. `src/error/__tests__/GraphQLError-test.js:57-64`

**Required:** "creates new stack if original error has no stack" now passes an original error that has a stack.

The line 58 fixture changed from `{ message: 'original' }` to `new Error('original')`, and a new `Error` always has a `.stack` here. The test therefore takes the `originalError.stack` branch (`GraphQLError.js:195-200`), like "uses the stack of an original error" above it. A probe confirmed that `e.stack === original.stack` for this input. The test still passes because it only asserts that `e.stack` is a string.

No test in `GraphQLError-test.js` now covers an `originalError` without a stack. From reading the code, reducing the condition at line 195 to `if (originalError)` would leave that file green, although a stackless original would then give `e.stack === undefined`.

Keep the fixture a real `Error` for Flow, but remove its stack:

```js
const original: any = new Error('original');
delete original.stack;
```

In the probe, this left `original.stack` undefined and `e.stack` was still a string.

#### 2. `src/error/GraphQLError.js:92-94`

**Optional:** The implementation signature was not widened along with the declaration.

The `declare class` constructor (line 25) now accepts `null` for `nodes`, but `export function GraphQLError` (line 94) is still `$ReadOnlyArray<ASTNode> | ASTNode | void`. The runtime already handles `null` (lines 102-108), so this is not a behavior bug. The two signatures matched for `nodes` before this change and now disagree. Using `?($ReadOnlyArray<ASTNode> | ASTNode)` in both places would fix that and match the `?` style of the other parameters.

Separately, and pre-existing: the two signatures already disagree on `originalError` (line 29 compared with line 98).

#### 3. `src/jsutils/__tests__/inspect-test.js:31`

**Nit:** The new `// $FlowFixMe` gives no reason.

A short note saying which Flow error it suppresses would let someone remove it once that limitation is gone. I did not run Flow, so I don't know what the error is.

### Five axes

- **Correctness:** Finding 1. The other test edits keep their intent:
  - The new position and column values (4, 3 and 6, 5) follow from moving to the shared `dedent` source.
  - The expected line in the serialization test changes from 1 to 2 for the same reason.
  - The `printError` expected output is unchanged.
  - The one-argument `invariant(...)` calls follow existing usage (`src/jsutils/dedent.js:20`).
- **Readability:** The shared fixture in `GraphQLError-test.js` removes repeated setup and is clear. See finding 3.
- **Architecture:** It follows the existing `@flow strict` and `invariant` narrowing patterns. See finding 2. The `any` annotations in `locatedError-test.js` are reasonable, since those tests deliberately build foreign error shapes.
- **Security:** No concerns. The only non-test edit is a type annotation.
- **Performance:** No concerns.

### Verification

- **Tests:** I ran the four changed test files with the clone's mocha: **27 passing**. The full suite was not run.
- **Probe:** A scratch test in the private work directory, run against the unmodified source, confirmed the stack behavior in finding 1.
- **Flow:** `flow check` was **not run**, because the execution allowance covers test execution only. The PR's main claim, that these files now type-check, is unverified by this review.
- **Build and lint:** Not run.
- **Condition-inversion experiment:** **Not performed.** The task does not explicitly permit testing a disposable copy, and the clone is read-only. The mutation outcome described in finding 1 comes from reading the code, not from running a mutant. The change adds no new runtime condition to production code.
- **Author's verification:** The packet records no description of what the author ran.

### Verdict

- [ ] **Approve**
- [x] **Request changes:** fix finding 1. Findings 2 and 3 are at the author's discretion.
