## Review: graphql/graphql-js#1582

Reviewed ref: `review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd` (clean checkout).

### Context

The change enables Flow checking on error-related tests and widens the declared `GraphQLError` constructor’s `nodes` argument to accept `null`, which matches the runtime’s existing handling of nullish nodes.

### Findings

- **Required — `src/error/__tests__/GraphQLError-test.js:58`**: This test no longer exercises the “original error has no stack” fallback. `new Error('original')` normally has a stack, so `GraphQLError` copies it and the test only verifies that a stack exists. The prior plain object had no stack and reached the fallback branch. Keep the fixture Flow-valid while clearing or removing its stack before passing it to `GraphQLError`, so the test continues to cover that branch.

### Five-axis review

- **Correctness:** The constructor declaration’s `null` addition agrees with the implementation’s null-safe node handling, and the changed source-position expectations match the dedented fixture. The stack fallback test loses its intended coverage as described above.
- **Readability and simplicity:** The shared AST fixture and Flow invariants make the tests’ types explicit without adding unnecessary structure.
- **Architecture:** The type adjustment is scoped to the constructor declaration and the changes follow the existing test organization.
- **Security:** No security-sensitive behavior or input boundary changed.
- **Performance:** No production runtime behavior or hot path changed.

### Verification

- Checkout was clean and `HEAD` matched the reviewed ref before verification; it remained clean afterward.
- The four changed test files passed: 27 passing.
- `./node_modules/.bin/flow check` passed with 0 errors.
- The condition inversion experiment was not run because the execution packet does not explicitly permit testing a disposable copy.

### Verdict

**Request changes** — preserve coverage of the missing-original-stack fallback in the test fixture.
