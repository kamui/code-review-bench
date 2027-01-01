# Code review: `main...review-head` (commit 7e39a122e)

Fixed point: `main` (5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11). Diff: 5 files, +48 / −47. Commits: `7e39a122e Enable Flow typings on errors tests + Fix typing for Error constructor`. No untracked files.

## Standards

**Scope:** 5 files, one commit. Read `.github/CONTRIBUTING.md`, `.eslintrc.yml`, `.prettierrc`, `.flowconfig`, and the `src/*/README.md` docs. Those READMEs describe usage, not code conventions. Ran the four touched test files with the repo's mocha binary: 27 passing. Did not run Flow or ESLint, so anything that depends on Flow's verdict is unconfirmed.

**Checked and clean:**
- `@flow strict` on the four test headers. This matches the repo's dominant convention (72 `@flow strict` test files on `main`, against 23 `@noflow`).
- The `any` annotations in `locatedError-test.js`. `any` is used in `src/` and other tests, and `.eslintrc.yml` sets `no-weak-types` to `any: false`.
- The `Kind` imports from `'../../'` and `'../../language'`. Both paths export it.
- Prettier/quote/semicolon style. Tooling enforces this, so it was not reviewed.

### 1. `src/error/GraphQLError.js:25`: declared constructor type no longer matches the implementation
- **Category:** documented-standard
- **Hard or judgement:** judgement call. The mismatch is real, but its severity depends on how Flow treats the `declare class` against the implementation.
- **Standard:** `.github/CONTRIBUTING.md`, "Coding Style": "Use [Flow types]". The public type is now inconsistent with the code it describes.
- **Hunk:**
  ```
  -    nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void,
  +    nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void | null,
  ```
  The implementation at line 94 still reads `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void,`. The runtime already tolerates `null` (`Array.isArray(null)` is false), so the declaration now advertises an API the annotated implementation rejects.
- **Why it matters:** the commit exists to make the tests type-check. The only `null` in the tests is the `nodes` argument of `new GraphQLError('msg', null, null, null, null, original)`. The change widens the public signature to accommodate a test call, and does not widen the implementation to match.
- **Suggested fix:** pick one. Either widen line 94 too, so both signatures accept `null`, or leave both signatures alone and pass `undefined` in the test. The second option keeps the public API unchanged. Re-run Flow to confirm the result.

### 2. `src/error/__tests__/printError-test.js:62` (and `:76`): `opA`/`opB` is a mysterious and misleading name
- **Category:** baseline-smell (Mysterious Name). CONTRIBUTING's "Avd abbr wrds" (avoid abbreviated words) corroborates it.
- **Hard or judgement:** judgement call. The repo's tests already use `doc`, and `ast` is used everywhere, so the abbreviation rule is not strictly enforced.
- **Hunk:**
  ```
  +    const opA = docA.definitions[0];
  +    invariant(opA && opA.kind === Kind.OBJECT_TYPE_DEFINITION && opA.fields);
  +    const fieldA = opA.fields[0];
  ```
  The same pattern is repeated with `opB` at line 76.
- **Why it matters:** `op` reads as "operation", but the node is an `ObjectTypeDefinition` (a type definition, not an operation). Elsewhere in the same test file the name is accurate. A reader will be misled.
- **Suggested fix:** rename to `typeDefA` / `typeDefB` (or `definitionA` / `definitionB`).

### 3. `src/error/__tests__/printError-test.js:52–83`: duplicated navigation block for sources A and B
- **Category:** baseline-smell (Duplicated Code)
- **Hard or judgement:** judgement call, nit-level.
- **Hunk:** the A block (`docA = parse(...)`, `opA = docA.definitions[0]`, `invariant(...)`, `fieldA = opA.fields[0]`) at lines 52–64 and the B block at lines 66–78 are the same five-step shape. The change adds invariant boilerplate to both copies.
- **Why it matters:** the duplication was already there before this commit. The diff doubles the invariant boilerplate and makes the shared shape harder to change in one place.
- **Suggested fix:** extract a small helper in the test file, for example `function getFirstFieldType(source: Source)` that parses the source, narrows it with `invariant`, and returns the field's `type`. Call it for A and B.

### 4. `src/jsutils/__tests__/inspect-test.js:31`: bare `// $FlowFixMe` with no reason
- **Category:** documented-standard, but weak. CONTRIBUTING has no written rule on this. The basis is the repo's own precedent.
- **Hard or judgement:** judgement call, nit-level.
- **Hunk:**
  ```
  +    // $FlowFixMe
       expect(inspect('"')).to.equal(String.raw`"\""`);
  ```
- **Why it matters:** the repo's `src/` suppressions carry a reason (`src/jsutils/isFinite.js:14` has `// $FlowFixMe workaround for: https://github.com/facebook/flow/issues/4441`). A bare suppression hides why Flow objects and whether it is still needed. The line is also in `jsutils`, not in the errors tests the commit message describes.
- **Suggested fix:** state the reason in the comment, or remove the suppression if Flow no longer needs it. Confirm with Flow.

### Not counted (outside the Standards axis)
- **`src/error/__tests__/GraphQLError-test.js`, "creates new stack if original error has no stack":** the fixture changed from `{ message: 'original' }` to `new Error('original')`. `new Error` always has a `stack`, so the test no longer reaches the `Error().stack` fallback at `GraphQLError.js:204–205`, even though its name still says "has no stack". This is a test-intent regression, and it should go to the correctness reviewer. The fix is to cast the fixture to `any` or use a shape that type-checks without a stack, not to change the test's intent.
- **Commit scope:** the commit message says "errors tests", but it also changes `src/jsutils/__tests__/inspect-test.js`. No documented rule covers this, so it is not counted.

**Standards findings: 4** (1 documented-standard, 3 baseline-smell; all judgement calls, none hard). Suppressed the smells the repo endorses: `any` in tests and `doc` as a variable name.

## Spec

No spec available. The pull-request body is empty and the change references no originating issue. The Spec sub-agent was skipped.

---

**Summary:** Standards: 4 findings (0 hard, 4 judgement calls). Worst within Standards: finding 1, the `GraphQLError` constructor declaration widened to `| null` while the implementation is unchanged. Spec: skipped, no spec available.
