## Review: Enable Flow typings on errors tests + Fix typing for Error constructor (`graphql/graphql-js#1582`)

**Verdict: Request changes.** One test has lost the case it is named for, and the fix is one line. The rest of the change is sound.

Reviewed ref: `review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd`, against `main` at `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11`. The checkout was clean and on this ref before and after the tests.

### Context

The PR turns on `@flow strict` in four test files and lets the declared `GraphQLError` constructor accept `null` for `nodes`. There is no runtime change to the library.

### Findings

#### Regressions introduced by this change

1. **`src/error/__tests__/GraphQLError-test.js:58`: the "original error has no stack" test no longer uses an error without a stack.**

The input changed from `{ message: 'original' }` to `new Error('original')`, which has a stack. The constructor therefore takes the `originalError && originalError.stack` branch (`src/error/GraphQLError.js:195`) and copies the original's stack. The test still passes because it only asserts that `e.stack` is a string. It now repeats the case above it, "uses the stack of an original error".

I ran both inputs through the head constructor. The old one creates a new stack; the new one reuses `original.stack`. No other test under `src` covers an original error without a stack. If the guard were reduced to `if (originalError)`, such errors would get `stack: undefined` and no test would be aimed at catching it.

Keep the stackless input and loosen its type, as this PR already does in `locatedError-test.js`:

```js
const original: any = { message: 'original' };
```

2. **Optional:** **`src/error/GraphQLError.js:94`: the constructor function's `nodes` type was not updated with the class declaration.**

The PR adds `null` to `nodes` in `declare class GraphQLError` (line 25), but the `export function GraphQLError` signature still has `ASTNode | void`. The implementation already handles `null`, so nothing changes at runtime, but the two hand-maintained signatures now disagree on this parameter. Consider using the same type in both places. `nodes?: ?($ReadOnlyArray<ASTNode> | ASTNode)` would also match the `?T` style of the neighbouring parameters.

#### Pre-existing problems

None reported.

### Five axes

- **Correctness:** Accepting `null` for `nodes` matches what the constructor already does. The updated positions and locations match the new dedented fixture. Finding 1 is the exception.
- **Readability:** Sharing one parsed fixture removes repeated setup, and the `invariant` checks narrow types without casts.
- **Architecture:** The tests reuse the existing `dedent` and `invariant` helpers. Finding 2 covers the mismatched signatures.
- **Security:** No concerns; this changes only types and tests.
- **Performance:** No concerns; there is no runtime change.

### Verification

- **Tests:** The four changed test files pass at the reviewed ref (27 passing, Node v24.21.0). I did not run the full suite.
- **Finding 1:** Confirmed with a scratch mocha probe in the private work directory, which recorded whether each input created a new stack or reused the original.
- **Flow and lint:** Not run, because the execution allowance covers only focused tests. I have not confirmed that the new `@flow strict` annotations pass `flow check`, which is the main claim of this PR, or that the suggested fixes do. Confirm `npm run check` and `npm run lint` are green before merging.
- **Condition inversion:** Not performed, because the task does not explicitly permit testing a modified copy. The effect of weakening the guard in finding 1 comes from reading the code.
- **Author's verification:** The PR body is empty, so it does not say what was run.

### Recommendation

- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Restore the stackless input in finding 1. Finding 2 is optional.
