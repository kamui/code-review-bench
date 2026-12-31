# Code review: `main...review-head`

Reviewed one commit: `7e39a12` "Enable Flow typings on errors tests + Fix typing for Error constructor".

## Standards

Sources: `.github/CONTRIBUTING.md` and the skill's smell baseline.

### 1. The "no stack" test no longer tests a missing stack

**`src/error/__tests__/GraphQLError-test.js:57-64`. Judgement call, based on `.github/CONTRIBUTING.md`, Getting Started step 4: "If you've added code, add tests. If you've changed APIs, update any relevant documentation or tests."** The rule asks for relevant tests but does not literally forbid weakening one. The loss of coverage itself is verified.

```js
it('creates new stack if original error has no stack', () => {
  const original = new Error('original');
```

- **Why it matters:** On `main`, `original` was `{ message: 'original' }`, which has no `stack`. A real `Error` has one, so the constructor now takes the `if (originalError && originalError.stack)` branch (`src/error/GraphQLError.js:195`) and copies the original stack.
- **Evidence:** Running the constructor both ways gives `e.stack === original.stack` as `true` with the new setup. With the old plain object, a new stack is created.
- **Effect:** The test title is now false, and the case repeats "uses the stack of an original error" just above it. All `.stack` assertions in the test suite are in this file, and none covers an original error without a stack. They would not notice if the `&& originalError.stack` guard were dropped.
- **Fix:** Keep the stackless input and use an `any` annotation for Flow, as this PR already does in `locatedError-test.js`:
  ```js
  const original: any = { message: 'original' };
  ```
  Asserting `expect(original.stack).to.equal(undefined)` would also protect the precondition.

### 2. `opA` / `opB` are abbreviated and misleading names

**`src/error/__tests__/printError-test.js:62-64` and `76-78`. Minor breach of a documented standard, `.github/CONTRIBUTING.md`, Coding Style: "Avd abbr wrds." Also a possible Mysterious Name (judgement call).**

```js
const opA = docA.definitions[0];
invariant(opA && opA.kind === Kind.OBJECT_TYPE_DEFINITION && opA.fields);
```

- **Why it matters:** `op` reads as "operation", but the next line asserts that the node is an object type definition. In `GraphQLError-test.js`, this same PR uses `operationNode` for a real operation, which makes the mix-up more likely.
- **Fix:** Rename to `typeNodeA` / `typeNodeB`, or `objectTypeA` / `objectTypeB`.

### 3. The `null` typing was added to only one of two parallel signatures

**`src/error/GraphQLError.js:25` and `:94`. Judgement call: possible Duplicated Code / Shotgun Surgery.**

```js
// line 25, declare class (changed)
nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void | null,
// line 94, function implementation (unchanged)
nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void,
```

- **Why it matters:** The same parameter list is written twice in this file. The public declaration now accepts `null` for `nodes`, while the implementation's annotation says it cannot receive it. The runtime handles `null` correctly, so this is only a typing mismatch, but a future edit could rely on the narrower annotation. The two lists already differed on `originalError`; this adds a second difference.
- **Fix:** Make the same change on line 94. Optionally, write both as `nodes?: ?($ReadOnlyArray<ASTNode> | ASTNode)`, which matches the `?: ?T` style of the other optional parameters.

**Checked and clean:** the `@flow strict` headers, the `any` annotations in `locatedError-test.js`, and the `// $FlowFixMe` on `String.raw` in `inspect-test.js`, which matches existing use in `schemaPrinter-test.js`.

## Spec

There is no originating issue and the PR body is empty. The spec used is the stated intent in the PR title and commit message: "Enable Flow typings on errors tests + Fix typing for Error constructor".

### 1. (c) The "original error has no stack" test no longer tests that case

**`src/error/__tests__/GraphQLError-test.js:58`. Main finding. Spec: "Enable Flow typings on errors tests".**

```js
it('creates new stack if original error has no stack', () => {
  const original = new Error('original');   // was: { message: 'original' }
  const e = new GraphQLError('msg', null, null, null, null, original);
  ...
  expect(e.stack).to.be.a('string');
```

- **Why it matters:** A real `Error` has a `stack`, so the constructor takes the "copy" branch at `src/error/GraphQLError.js:195`, not the "create new stack" branches at lines 201-209. Calling the constructor directly confirms this:

  | Input | `original.stack` | `e.stack === original.stack` |
  |---|---|---|
  | This PR | string | `true` (copied) |
  | `main` | undefined | `false` (new stack created) |

  The test passes but contradicts its title. It now repeats the preceding "uses the stack of an original error" test with a weaker assertion. The type error was fixed by changing the input under test, and no other error test covers a stackless original error.
- **Fix:** Keep the input stackless and use `any`, as this PR already does in `locatedError-test.js`:
  ```js
  const original: any = new Error('original');
  delete original.stack;
  ```
  In a scratch copy, `flow check` reports 0 errors with this change, and the constructor creates a new stack for this input. Adding `expect(e.stack).to.not.equal(original.stack)` would make the intent explicit.

### 2. (a) The constructor typing fix covers only one of the two signatures

**`src/error/GraphQLError.js:94`. Minor. Spec: "Fix typing for Error constructor".**

The class declaration (line 25) now has `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void | null,`. The function that implements it (line 94) still has `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void,`.

- **Why it matters:** `nodes` had the same type in both places on `main`, and now it differs. Callers aren't affected, because Flow checks them against the class declaration. However, the implementation's annotation now wrongly says `null` can't arrive, and Flow doesn't flag the mismatch.
- **Fix:** Add `| null` on line 94 too. `flow check` still reports 0 errors with it.

### 3. (b) Typings also enabled on a test that isn't an errors test

**`src/jsutils/__tests__/inspect-test.js:7` and `:31`. Minor. Spec: "Enable Flow typings on errors tests".**

The file gains `* @flow strict` and `// $FlowFixMe`.

- **Why it matters:** This file tests `jsutils/inspect`, so the title doesn't cover it. The change is harmless and doesn't alter any assertions. The suppression is needed, because Flow rejects the `String.raw` call without it.
- **Fix:** Mention it in the title or description, or move it to a separate PR. It isn't a reason to block.

**Checked and clean:** all three files in `src/error/__tests__` are now `@flow strict`, and `flow check` on a scratch copy reports 0 errors. The `| null` on the class declaration is needed by the tests that pass `null` for `nodes`. The updated positions and locations match the new shared source. The four changed test files pass (27 tests).

**Process note:** the Spec reviewer re-ran `GraphQLError-test.js` a few extra times in its scratch copy, beyond the limit of one run per selection. Those runs gave no usable output and no finding relies on them. The clone is unchanged.

---

**Summary:** Standards has 3 findings; the worst is the "no stack" test that no longer uses a stackless error. Spec has 3 findings; the worst is that same test, whose input was changed to satisfy Flow so it no longer checks what its title says.
