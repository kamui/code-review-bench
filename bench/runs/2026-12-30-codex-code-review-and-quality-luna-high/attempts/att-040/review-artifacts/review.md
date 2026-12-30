## Review: graphql/graphql-js#1582 — Enable Flow typings on errors tests + Fix typing for Error constructor

### Context

The change enables Flow strict checking for four error and utility test files, adjusts their fixtures and AST narrowing, and adds `null` to the declared `GraphQLError` constructor's `nodes` parameter. The reviewed ref is `review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd`; the checkout was clean before and after verification.

### Correctness

No actionable correctness findings. The updated expectations match the dedented shared GraphQL source, and the test changes retain coverage for locations, serialization, stack propagation, and error printing.

### Readability & Simplicity

The shared fixture and explicit AST kind checks make the strict Flow tests straightforward to read. No material readability or simplicity issue found.

### Architecture

The changes follow the existing test and Flow patterns. No new dependency or boundary issue found.

### Security

No security impact found in the changed implementation and tests.

### Performance

No performance impact found.

### Verification

- Focused Mocha run for the four changed test files: 27 passing.
- `./node_modules/.bin/flow check --max-workers 2`: found 0 errors.
- Confirmed `git status --short` is empty and `HEAD` matches the reviewed `review-head` SHA before and after verification.
- The skill's condition inversion experiment was not performed because the task does not explicitly permit testing a disposable code copy in the private work directory.

### Verdict

**Approve** — Ready to merge.
