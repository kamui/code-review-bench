## Review: graphql/graphql-js#1582 — Enable Flow typings on errors tests + Fix typing for Error constructor

### Context

Reviewed the committed range `main...review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd`. The change adds `null` to the declared `GraphQLError` constructor’s `nodes` type and enables Flow strict checking in four test files.

### Findings

**src/error/__tests__/GraphQLError-test.js:57-61**

The test named “creates new stack if original error has no stack” now constructs `new Error('original')`, which normally has a stack. This exercises the branch that copies `originalError.stack`, rather than the fallback that creates a new stack when the original error has none. The prior fallback coverage is therefore lost, and the test name no longer describes what it verifies. Keep the input typed as `Error` but explicitly remove or omit its stack so the test reaches the fallback branch.

This is a regression introduced by the change: the test previously used a stackless object and covered the fallback. The production stack behavior itself was not changed.

### Five-axis review

- **Correctness:** The constructor annotation matches the existing runtime handling of `null`. The test change above drops coverage for a stack fallback branch.
- **Readability & simplicity:** The updated test setup is straightforward; its “no stack” case is misleading as written.
- **Architecture:** The changes remain within the constructor typing and relevant tests.
- **Security:** No security concerns found in the changed code.
- **Performance:** No performance concerns found in the changed code.

### Verification

- Confirmed `git status --short` was empty and `git rev-parse HEAD` matched the reviewed `review-head` ref (`7e39a122eea9292eeffa6905ffdf8a60c5161cfd`) before inspection.
- No tests or build were run.
- The condition inversion experiment was not performed because the task does not explicitly permit testing a disposable copy in the private work directory.
- The reviewed clone was not modified.

### Verdict

**Request changes** — restore coverage for the original-error-without-stack fallback before merging.
