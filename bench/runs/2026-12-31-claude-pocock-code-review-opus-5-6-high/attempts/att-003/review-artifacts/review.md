# Code review: `main...review-head`

One commit (`7e39a12`), five files. The four changed test files pass offline under mocha. Flow and lint were not run, so whether the files type-check is unverified.

## Standards

Sources: `.github/CONTRIBUTING.md` (Coding Style) plus the smell baseline. Rules that ESLint, Prettier or Flow already enforce were skipped.

### 1. `opA` / `opB` are abbreviated, and they are not operations

- **Label:** hard violation (minor)
- **Location:** `src/error/__tests__/printError-test.js:62-64` and `:76-78`
- **Standard:** `.github/CONTRIBUTING.md`, Coding Style: "Avd abbr wrds." Also a possible **Mysterious Name**.

```js
const opA = docA.definitions[0];
invariant(opA && opA.kind === Kind.OBJECT_TYPE_DEFINITION && opA.fields);
const fieldA = opA.fields[0];
```

- **Why it matters:** `op` reads as "operation", but the next line asserts that the node is an `OBJECT_TYPE_DEFINITION`. An operation is a different AST node here: `GraphQLError-test.js` uses `operationNode` for a real `OPERATION_DEFINITION`.
- **Suggested fix:** Rename to `typeDefinitionA` / `typeDefinitionB`, or `typeNodeA` / `typeNodeB`.

### 2. Test title no longer describes what the test does

- **Label:** judgement call
- **Location:** `src/error/__tests__/GraphQLError-test.js:57-58`
- **Smell:** possible **Mysterious Name**, applied to a test title

```diff
   it('creates new stack if original error has no stack', () => {
-    const original = { message: 'original' };
+    const original = new Error('original');
```

- **Why it matters:** `new Error('original')` has a stack, so the test now takes the opposite branch, `if (originalError && originalError.stack)` at `src/error/GraphQLError.js:195`. No new stack is created; `e.stack` is `original.stack`. The test still passes because it only checks that `e.stack` is a string. It now repeats "uses the stack of an original error" (line 41) with a weaker assertion, and nothing in this file covers an original error without a stack.
- **Suggested fix:** Keep the stackless fixture and satisfy Flow another way, for example `const original: any = { message: 'original' };`. This commit already uses `: any` that way in `locatedError-test.js`.

### 3. Constructor type widened in only one of its two signatures

- **Label:** judgement call
- **Location:** `src/error/GraphQLError.js:25`, compared with the unchanged `:94`
- **Smell:** possible **Duplicated Code**. The parameter list was already written twice, and this change makes the copies differ further.

```js
// declare class (line 25, changed)
nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void | null,
// implementation (line 94, unchanged)
nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void,
```

- **Why it matters:** The declaration now accepts `null`, but the implementation's annotation says it does not. `null` is handled correctly at runtime, so only the types are affected. The new form also departs from the `?: ?T` style of the neighbouring parameters.
- **Suggested fix:** Update both signatures, ideally in the neighbouring style: `nodes?: ?($ReadOnlyArray<ASTNode> | ASTNode)`. The `originalError` mismatch between lines 29 and 98 predates this change.

### 4. Same parse-and-narrow sequence written twice in one test

- **Label:** judgement call (low priority)
- **Location:** `src/error/__tests__/printError-test.js:52-64` and `:66-78`
- **Smell:** possible **Duplicated Code**

```js
invariant(opA && opA.kind === Kind.OBJECT_TYPE_DEFINITION && opA.fields);
const fieldA = opA.fields[0];
// ...
invariant(opB && opB.kind === Kind.OBJECT_TYPE_DEFINITION && opB.fields);
const fieldB = opB.fields[0];
```

- **Why it matters:** The A/B pair existed before, but each half grew from a one-line lookup to three statements, plus a shared `invariant(fieldA && fieldB)`. The setup now obscures what the test checks.
- **Suggested fix:** Optionally add a small local helper, such as `parseFirstField(source)`, that parses, narrows and returns the field. Leaving it is defensible for only two uses.

## Spec

Spec used: there is no originating issue and the PR body is empty, so the only requirement text is the PR title, which is also the commit message: "Enable Flow typings on errors tests + Fix typing for Error constructor".

All three files in `src/error/__tests__/` moved from `@noflow` to `@flow strict`, and the declared constructor now accepts `null` for `nodes`.

### 1. The "original error has no stack" test no longer tests that case

- **Category:** (c) looks implemented, but the implementation is wrong
- **Location:** `src/error/__tests__/GraphQLError-test.js:58`
- **Spec line:** "Enable Flow typings on errors tests"
- **Evidence:** The fixture changed from `{ message: 'original' }`, which has no `stack`, to `new Error('original')`, which has one. At `src/error/GraphQLError.js:195`, `if (originalError && originalError.stack)` is now true, so the test copies the original stack instead of creating a new one. The remaining assertion, `expect(e.stack).to.be.a('string')`, passes on either branch.
- **Why it matters:** The spec asks for typings, not a change in what is tested. The fallback for an original error without a stack has lost its only explicit test. If line 195 became `if (originalError)`, such an error would give `e.stack === undefined` and this test would still pass.
- **Suggested fix:** Keep the input stackless while satisfying Flow, with either `const original: any = { message: 'original' };` or `const original: any = new Error('original'); original.stack = undefined;`. Asserting `expect(original.stack).to.equal(undefined)` would also guard the precondition.

### 2. The constructor typing fix covers only one of two signatures

- **Category:** (a) partial, low severity
- **Location:** `src/error/GraphQLError.js:94` (compare line 25)
- **Spec line:** "Fix typing for Error constructor"
- **Evidence:** The `declare class` constructor now has `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void | null`. The function that implements it still has `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void`.
- **Why it matters:** The two hand-maintained signatures now disagree about `nodes`, and the function body is annotated as if `null` cannot arrive. There is no runtime effect, because lines 102-108 already turn `null` into `undefined`.
- **Suggested fix:** Add `| null` on line 94 as well.

### 3. Flow was also enabled on a test outside the errors tests

- **Category:** (b) scope creep, trivial
- **Location:** `src/jsutils/__tests__/inspect-test.js:7` and `:31`
- **Spec line:** "Enable Flow typings on errors tests"
- **Evidence:** This file tests `jsutils/inspect`, not anything in `src/error`. It moved to `@flow strict` and gained a bare `// $FlowFixMe` above the `String.raw` assertion.
- **Why it matters:** The title and commit message don't mention it. It is harmless and follows the existing pattern at `src/utilities/__tests__/schemaPrinter-test.js:178`.
- **Suggested fix:** Mention it in the commit message or split it out. It should not block the change.

## Summary

Standards: 4 findings (1 hard, 3 judgement calls), worst is the `opA`/`opB` naming, the only documented-standard breach. Spec: 3 findings, worst is the "no stack" test that no longer tests an error without a stack.
