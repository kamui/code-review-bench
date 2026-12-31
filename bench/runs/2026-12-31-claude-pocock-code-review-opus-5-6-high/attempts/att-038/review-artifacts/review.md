# Code review: `main...review-head` (7e39a12)

The four changed test files pass under mocha (27 tests). Flow, eslint and prettier were not run, so it is unconfirmed that the newly `@flow strict` files type-check.

## Standards

Sources: `.github/CONTRIBUTING.md`, the module READMEs and the smell baseline.

### Documented-standard violations

**1. `opA` / `opB` are abbreviated and inaccurate** (hard violation, minor): `src/error/__tests__/printError-test.js:62-64` and `:76-78`

Standard: `.github/CONTRIBUTING.md`, "Coding Style": "Avd abbr wrds."

```js
const opA = docA.definitions[0];
invariant(opA && opA.kind === Kind.OBJECT_TYPE_DEFINITION && opA.fields);
```

**Why it matters:** `op` abbreviates "operation", but the next line asserts that the node is an `OBJECT_TYPE_DEFINITION`. The name is therefore also a possible **Mysterious Name**.

**Suggested fix:** Rename to `typeNodeA` / `typeNodeB` or `objectTypeA` / `objectTypeB`.

### Judgement calls

**2. Test title no longer matches the test: possible Mysterious Name / Duplicated Code** (judgement call): `src/error/__tests__/GraphQLError-test.js:57-64`

```diff
   it('creates new stack if original error has no stack', () => {
-    const original = { message: 'original' };
+    const original = new Error('original');
```

**Why it matters:** `new Error('original')` has a `stack`, so the constructor copies it (`src/error/GraphQLError.js:195`) and never creates a new one. The test now repeats "uses the stack of an original error" (lines 41-55) with weaker assertions. No other test in this file passes an original error without a stack, and because this one still passes, the lost coverage is hidden.

**Suggested fix:** Keep the input stackless in a way Flow accepts, for example `const original: any = { message: 'original' };`. This commit already uses `: any` that way in `locatedError-test.js:29,41`. Alternatively, build an `Error` and clear its `stack`.

**3. Constructor signature updated in only one of two places: possible Duplicated Code** (judgement call): `src/error/GraphQLError.js:25`, compared with the unchanged line 94

```js
nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void | null,   // declare class, line 25
nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void,          // function GraphQLError, line 94
```

**Why it matters:** The parameter list is written twice, and this change makes the two copies disagree on `nodes`. They already disagreed on `originalError` (lines 29 and 98). A reader of the implementation would conclude that `null` isn't allowed, though the body handles it. There is no runtime effect.

**Suggested fix:** Add `| null` on line 94 as well. Optionally, write both as `?`-prefixed maybe types, like the neighbouring parameters.

**4. Repeated extract-and-assert steps: possible Duplicated Code** (judgement call): `src/error/__tests__/printError-test.js:52-80`

The parse → `definitions[0]` → `invariant(kind && fields)` → `fields[0]` sequence appears twice, differing only in the A/B suffix, field type and source name. The duplication existed before, but the new invariants lengthen each copy.

**Why it matters:** Low impact. Spelling out test setup is reasonable, and the bare `invariant(...)` for type refinement matches existing tests.

**Suggested fix:** Optional: a small local helper that returns the first field's type from a source.

**5. Unexplained `$FlowFixMe`** (judgement call, minor; not one of the named baseline smells): `src/jsutils/__tests__/inspect-test.js:31`

```js
// $FlowFixMe
expect(inspect('"')).to.equal(String.raw`"\""`);
```

**Why it matters:** Nothing says which error is suppressed or when the comment can go. The suppressions in `objectValues.js`, `isInteger.js` and `isFinite.js` link to a Flow issue. `schemaPrinter-test.js:178` already has a bare one, also for `String.raw`, so there is precedent both ways.

**Suggested fix:** Add a short reason, for example that it relates to Flow's typing of `String.raw`.

## Spec

There is no originating issue and the pull-request body is empty. The spec used is the author's title, identical to the commit message: "Enable Flow typings on errors tests + Fix typing for Error constructor".

### Missing or partial

**1. The constructor typing fix reaches only one of the two signatures** (low): `src/error/GraphQLError.js:94` (the fix itself is at line 25)

Spec: "Fix typing for Error constructor"

`null` was added to `nodes` in the `declare class` constructor. The implementing function still says `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void`.

**Why it matters:** The two signatures matched for `nodes` before this commit and now disagree. There is no runtime effect, because the body (lines 102-108) already treats `null` as absent. Callers are probably checked against the `declare class`, so this looks like a consistency gap, not a type error.

**Suggested fix:** Add `| null` on line 94 too.

The "Enable Flow typings on errors tests" half is complete: all three files in `src/error/__tests__/` moved from `@noflow` to `@flow strict`.

### Not asked for

**2. A non-error test file was converted as well** (low): `src/jsutils/__tests__/inspect-test.js:7` and `:31`

Spec: "Enable Flow typings on errors tests"

This file tests the `inspect` utility in `jsutils`, not errors. The commit switches it to `@flow strict` and adds a bare `// $FlowFixMe` above the `String.raw` assertion.

**Why it matters:** The title doesn't mention this change, and the suppression gives no reason. The change is harmless and in the same spirit as the rest.

**Suggested fix:** Split it out or mention it in the title or description, and add a reason to the `$FlowFixMe`.

### Implemented, but looks wrong

**3. The "no stack" test no longer tests an error without a stack** (medium): `src/error/__tests__/GraphQLError-test.js:57-64`, specifically line 58

Spec: "Enable Flow typings on errors tests". This asks for typing, not for a change in what the tests cover.

In `creates new stack if original error has no stack`, the original error changed from `{ message: 'original' }` to `new Error('original')`, which has a `stack`. The constructor now takes the `originalError && originalError.stack` branch (`src/error/GraphQLError.js:195`) and copies the original stack. It never reaches the fallback at lines 201-208 that the test is named for.

**Why it matters:** The test still passes because it only asserts that `e.stack` is a string. If the constructor stopped creating a stack for a stackless original error, this test would not catch it.

**Suggested fix:** Keep the stackless input and bypass the type, as this commit already does in `locatedError-test.js:29` and `:41`: `const original: any = { message: 'original' };`. Alternatively, keep the `Error` and clear its stack before use.

## Summary

Standards: 5 findings (1 hard violation, 4 judgement calls), the worst being the "no stack" test that no longer matches its title (`GraphQLError-test.js:57-64`). Spec: 3 findings, the worst being the lost coverage of an original error without a stack (`GraphQLError-test.js:57-64`).
