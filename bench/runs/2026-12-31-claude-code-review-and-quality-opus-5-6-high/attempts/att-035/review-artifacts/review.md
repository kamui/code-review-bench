## Review: Enable Flow typings on errors tests + Fix typing for Error constructor (#1582)

**Verdict: Request changes.** One test lost the case it is named for, and the fix is one line. The rest of the change is sound.

**Reviewed ref:** `review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd`, against `main` at `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11`. The checkout was clean before and after the review, and HEAD matches the PR head.

**What it does:** Moves four test files from `@noflow` to `@flow strict`, and lets the declared `GraphQLError` constructor accept `null` for `nodes`. Runtime code is unchanged.

### Findings

#### Regressions introduced by this change

1. `src/error/__tests__/GraphQLError-test.js:58`: The "no stack" test no longer tests an error without a stack. The fixture changed from `{ message: 'original' }` to `new Error('original')`, which always has a stack here. `GraphQLError` therefore takes the `originalError.stack` branch (`src/error/GraphQLError.js:195`), and this test now duplicates "uses the stack of an original error" above it. The assertions still pass because the copied stack is also a string.

   I confirmed this with a probe: the test never reaches the fallback, and no test in the full suite reaches it with a stackless `originalError`. If someone dropped the `&& originalError.stack` check, such errors would get `stack: undefined` and the suite would stay green.

   Keep the original fixture and loosen only its type, as this PR already does in `locatedError-test.js`:

   ```js
   const original: any = { message: 'original' };
   ```

#### Suggestions

2. **Optional:** `src/error/GraphQLError.js:94`: The constructor declaration now accepts `null` for `nodes` (line 25), but the implementation signature still says `$ReadOnlyArray<ASTNode> | ASTNode | void`. The runtime already handles `null`, so this is only an annotation mismatch. Consider updating both, using the `?` form that the neighbouring parameters use:

   ```js
   nodes?: ?($ReadOnlyArray<ASTNode> | ASTNode),
   ```

3. **Nit:** `src/jsutils/__tests__/inspect-test.js:31`: This `$FlowFixMe` doesn't say what it suppresses. A short reason, like the ones in `src/jsutils/isFinite.js` and `objectValues.js`, would tell a later reader when it can be removed.

### Five axes

- **Correctness:** Finding 1 is the only problem. The updated positions and columns match the new shared `dedent` source, and accepting `null` matches what the constructor already does.
- **Readability:** Sharing one parsed fixture removes repeated setup. The `invariant` checks follow the pattern used in other typed tests.
- **Architecture:** No new dependencies or abstractions. Finding 2 covers the mismatched signatures.
- **Security:** No impact; only annotations and tests changed.
- **Performance:** No impact; there is no runtime change.

### Verification

- **Changed test files:** All 27 tests in `src/error/__tests__` and `inspect-test.js` pass.
- **Full mocha suite:** 1547 of 1549 tests pass on Node 24.21.0. The two failures are pre-existing: "Lexer can be JSON.stringified or util.inspected" and "Parser contains location information that only stringifys start/end". Both rely on a custom `.inspect()` method that newer Node versions ignore, and this PR doesn't touch that code.
- **Stack fallback:** Probed with scratch scripts outside the clone. The PR's fixture copies the original stack; the previous fixture creates a new one.
- **Not run:** Flow, ESLint and the build, because only mocha was permitted. Since this is mainly a typing change, `npm run check` and `npm run lint` should pass before merge.
- **Condition inversion experiment:** Not performed, because the task didn't explicitly permit testing a modified copy. The PR also adds no runtime condition to invert. The claim in finding 1 about dropping the check comes from the probe and from reading the code.

### Merge recommendation

**Request changes.** Restore the stackless fixture in finding 1, then this is ready to merge once Flow and lint pass. Findings 2 and 3 are optional.
