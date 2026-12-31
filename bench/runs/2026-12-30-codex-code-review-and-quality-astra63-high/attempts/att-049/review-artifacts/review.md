## Review: Enable Flow typings on errors tests + Fix typing for Error constructor

### Context

PR #1582 enables strict Flow checking in four test files and updates the public `GraphQLError` constructor type to accept `null` for `nodes`. The runtime already treated `null` as omitted.

### Correctness

**Restore coverage for an original error without a stack.** `src/error/__tests__/GraphQLError-test.js:58` — The previous fixture had no `stack`. In Node, `new Error('original')` already has one, so `GraphQLError.js:195–200` copies it just as in the preceding test. The string assertion would still pass if the constructor started copying `undefined` whenever a stackless original was supplied. Keep the typed `Error` and call `Object.defineProperty(original, 'stack', { value: undefined })` before constructing `GraphQLError`. The existing assertion will then check that the wrapper generates a stack.

### Readability

The shared, dedented query removes repeated parsing setup. The updated offsets and line numbers match the new fixture.

### Architecture

**Optional:** Keep the two `nodes` annotations in sync. `src/error/GraphQLError.js:25` — The constructor declaration now accepts `null`, but the implementation parameter at line 94 still excludes it. The runtime guard already handles `null`, yet Flow checks the function body against a narrower set of inputs than callers can supply. Add `| null` to the implementation parameter as well.

### Security

The change introduces no new runtime input paths or dependencies.

### Performance

Production execution is unchanged. The location tests now share one parsed document.

### Verification

- Reviewed `main...review-head`. The checkout was clean before and after testing, and `HEAD` matched `review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd`.
- All 27 tests in the four changed suites passed with the local Mocha binary. `git diff --check` passed.
- The packet supplied no build or Flow results. The execution allowance covered focused Mocha tests only, so the build and Flow check remain unverified. I skipped condition inversion because testing a modified disposable copy was not authorized.

### Verdict

**Request changes** — Restore the missing-stack test coverage before merging.
