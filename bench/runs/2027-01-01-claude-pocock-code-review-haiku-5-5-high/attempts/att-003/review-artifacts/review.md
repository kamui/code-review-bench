# Code review: `main...review-head`

Fixed point: `main` (5384d218). Head: `review-head` (7e39a122). One commit, 5 files, +48 / −47.
Commit list: `7e39a12 Enable Flow typings on errors tests + Fix typing for Error constructor`

## Standards

**Standards review: `main...review-head` (7e39a12), 5 files, read-only**

**1. printError-test.js:52, 62, 64, 66, 76, 78: abbreviated names (hard violation)**
- Standard: `.github/CONTRIBUTING.md`, Coding Style: "Avd abbr wrds" (avoid abbreviated words).
- Quoted: `const docA = parse(`, `const opA = docA.definitions[0];`, `const docB = parse(`, `const opB = docB.definitions[0];`
- The rename from `sourceA` to `docA` swaps a full word for an abbreviation. `op` is also an abbreviation of "operation".
- Fix: `documentA` / `documentB` for the parsed documents, and `definitionA` / `definitionB` for the definitions (see the next finding).
- Not flagged: `ast` (GraphQLError-test.js:22), `e`, or `fieldA`/`fieldB`. `ast` is the repo's usual term and the others are pre-existing or already full words.

**2. printError-test.js:62 and 76: Mysterious Name (judgement call)**
- Quoted: `const opA = docA.definitions[0];` and `const opB = docB.definitions[0];`
- These hold an `ObjectTypeDefinition` (`type Foo {`), not an operation, so "op" misleads the reader.
- Fix: `definitionA` / `definitionB`, as in finding 1.

**3. printError-test.js:52-64 and 66-78: Duplicated Code (judgement call)**
- Quoted: the parse → `invariant(x && x.kind === Kind.OBJECT_TYPE_DEFINITION && x.fields)` → `fields[0]` shape appears twice, once for A and once for B, differing only in the source text.
- Fix: a small local helper, for example `firstFieldOf(body, name)`, called twice. Keep it only if it reads clearly in the test file.

**4. inspect-test.js:31 and locatedError-test.js:29, 41: Flow escapes instead of types (judgement call)**
- Standard: `.github/CONTRIBUTING.md`, "Use Flow types."
- Quoted: `// $FlowFixMe` above `expect(inspect('"'))…` (inspect-test.js:31), and `const e: any = new Error(...)` (locatedError-test.js:29 and :41).
- The suppression does not say what error it hides. Flow was not run, so it is not established whether the underlying type is actually wrong.
- Fix: for the `$FlowFixMe`, type the value or state the reason in the comment. For the `any` casts, a short comment saying the object is deliberately malformed would be enough, or a named type for the ad-hoc error shape.

**Outside the Standards axis (correctness note, not a standards finding)**
- GraphQLError-test.js:57-58: the test is named "creates new stack if original error has no stack", but `const original = new Error('original');` always has a stack in V8. The branch the name describes is no longer exercised. A Flow-valid stackless original would be `const original: any = { message: 'original' };`, which matches the `any` pattern in finding 4.

**Checked and clean**
- GraphQLError.js:25: widening `nodes` to accept `null` has no standards breach. The tests already pass `null`.
- The removal of the repeated `new Source(...)` blocks from GraphQLError-test.js reduces duplication.
- `@flow strict` headers and the `dedent`/`invariant` imports are tooling or import-order matters, so they were skipped.
- No Speculative Generality, Shotgun Surgery, Divergent Change, Refused Bequest, or Middle Man in this change.

## Spec

No spec available. The pull-request body is empty, no commit message carries an issue reference, no spec file matched under `docs/`, `specs/`, or `.scratch/`, and no spec path was supplied. The Spec sub-agent was skipped.

## Summary

- Standards: 4 findings (1 hard violation, 3 judgement calls) plus 1 outside-axis correctness note. Worst within Standards: finding 1, abbreviated names in `printError-test.js` (hard violation of `.github/CONTRIBUTING.md`, "Avd abbr wrds").
- Spec: skipped, no spec available.
