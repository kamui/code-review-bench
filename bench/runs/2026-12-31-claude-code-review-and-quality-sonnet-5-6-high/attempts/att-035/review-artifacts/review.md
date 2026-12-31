## Review: Enable Flow typings on errors tests + Fix typing for Error constructor (`graphql/graphql-js#1582`)

**Reviewed ref:** `7e39a122eea9292eeffa6905ffdf8a60c5161cfd` (`review-head`, clean tree) against merge-base `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11`. The diff is 5 files, +48 / −47.

### Context
The change turns on `@flow strict` in four test files. It widens the declared `GraphQLError` constructor so `nodes` accepts `null`, which the tests already pass, and adjusts test fixtures to type-check. There is no runtime source change.

### Findings

#### Required
**`src/error/__tests__/GraphQLError-test.js:57-64` — the "no stack" test no longer tests the no-stack path (regression introduced by this change).**

The fixture changed from `{ message: 'original' }` to `new Error('original')`, which has a stack. `GraphQLError` therefore takes the `originalError && originalError.stack` branch (`src/error/GraphQLError.js:195`) and copies the original's stack. That is the case already covered by "uses the stack of an original error". The test still passes because `expect(e.stack).to.be.a('string')` holds on either path.

I confirmed this with a scratch probe against the head source:

- Base fixture: the original has no stack, and `e.stack === original.stack` is `false`.
- Head fixture: the original has a stack, and `e.stack === original.stack` is `true`.

By reading (not by mutation), dropping `&& originalError.stack` from that condition would leave this test green. A search of the test directories for `originalError` and `.stack` found no other test that targets this case.

Restore the stackless fixture and cast it to satisfy the `?Error` parameter type, as `locatedError-test.js` does with `any`. I have not checked this with Flow.

```js
const original: any = { message: 'original' };
```

#### Optional and nits
**Optional:** `src/error/GraphQLError.js:94` — the declared constructor at line 25 now accepts `nodes: null`, but the implementation signature still says `$ReadOnlyArray<ASTNode> | ASTNode | void`. Runtime behavior is fine, since `null` is falsy and yields `nodes: undefined`. The two signatures now disagree, so add `| null` to line 94 as well.

**Nit:** `src/error/__tests__/printError-test.js:62-78` — `opA` and `opB` hold object type definitions, not operations. Names such as `typeA` and `typeB` would match the `OBJECT_TYPE_DEFINITION` check beside them.

### Five axes
- **Correctness:** One test lost the coverage its name claims (above). The new expected offsets and locations (position 4, line 2 column 3; position 6, line 2 column 5) match the `dedent`ed source, and the tests pass.
- **Readability and simplicity:** Sharing one parsed `source` across the `GraphQLError` tests removes repetition. The only issue is the naming nit.
- **Architecture:** The type widening is in the right place and matches how the other optional parameters already allow `null`. The only gap is the implementation signature.
- **Security:** No concerns. The only non-test change is a type annotation.
- **Performance:** No concerns, for the same reason.

### Verification
- I ran the four changed test files once with mocha, using `@babel/register` and `@babel/polyfill`: 27 passing, exit 0.
- **Not run:** `flow check`, which is the main thing this change claims to satisfy, so the typing changes are unverified. Lint, the build and the full test suite were also not run. The execution allowance covered only focused test execution.
- **Condition inversion experiment not performed:** the task did not explicitly permit testing a disposable copy. The diff also adds no runtime condition to invert.
- The PR body is empty, so the author gives no account of what was tested.

### Verdict
**Request changes.** Enabling Flow on these tests is a worthwhile improvement, but the fixture change silently stops testing the stackless `originalError` fallback. The fix is one line. The other two items are optional.
