## Standards

- **Documented standard and possible Mysterious Name** — [printError-test.js:52–78](src/error/__tests__/printError-test.js:52) introduces `docA`, `docB`, `opA`, and `opB`. The coding style guide says “Avd abbr wrds.” In `const opA = docA.definitions[0]`, `opA` suggests an operation even though the next line checks for an object type definition. Use `documentA` and `objectTypeA`, with corresponding names for B. [CONTRIBUTING.md:82](.github/CONTRIBUTING.md:82)

- **Possible Duplicated Code** — [printError-test.js:62–80](src/error/__tests__/printError-test.js:62) repeats `invariant(opA && opA.kind === Kind.OBJECT_TYPE_DEFINITION && opA.fields)` and `const fieldA = opA.fields[0]` for B. A local `getFirstFieldType(document)` could check the definition and first field once for both sources.

- **Possible Duplicated Code** — [GraphQLError-test.js:68–79](src/error/__tests__/GraphQLError-test.js:68) repeats the node and source checks along with `expect(e.positions).to.deep.equal([4])` and `expect(e.locations).to.deep.equal([{ line: 2, column: 3 }])`. A small table of cases could run the same assertions for `fieldNode` and `[fieldNode]`.

- **Test regression** — [GraphQLError-test.js:58](src/error/__tests__/GraphQLError-test.js:58) supplies `new Error('original')`, which already has a stack on Node. The test named “creates new stack if original error has no stack” now exercises the same branch as the preceding stack preservation test. Delete `original.stack` before passing the error to the constructor.

## Spec

- **Lost regression coverage** — “Enable Flow typings on errors tests” — [GraphQLError-test.js:58](src/error/__tests__/GraphQLError-test.js:58) now supplies an `Error` with a stack. The test would pass if fallback stack creation broke. Set `original.stack = ''` before constructing `GraphQLError` and assert that the resulting stack is nonempty.

- **Partial constructor fix** — “Fix typing for Error constructor” — [GraphQLError.js:25](src/error/GraphQLError.js:25) accepts `null` for `nodes`, while the implementation signature on line 94 still excludes it. Align both annotations so Flow checks the implementation against the same inputs callers can supply.

- **Unrelated scope** — “Enable Flow typings on errors tests + Fix typing for Error constructor” — [inspect-test.js:7](src/jsutils/__tests__/inspect-test.js:7) enables Flow in a separate utility suite and adds a `$FlowFixMe` at line 31. This change is independent of the error tests and constructor.

All 27 focused Mocha tests passed. Flow was not run.

**Summary** — Standards has 4 findings, with lost stack fallback coverage the most serious. Spec has 3 findings, with the same loss of regression coverage the most serious.
