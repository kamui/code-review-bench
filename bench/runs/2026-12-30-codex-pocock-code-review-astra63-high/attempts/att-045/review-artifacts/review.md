## Standards

**Documented naming violation and possible Mysterious Name** — `src/error/__tests__/printError-test.js:52,62–64,66,76–78`. `.github/CONTRIBUTING.md:82` asks contributors to avoid abbreviated words. In `const opA = docA.definitions[0]` and `const opB = docB.definitions[0]`, `op` suggests an operation, yet both guards require `Kind.OBJECT_TYPE_DEFINITION`. Use `documentA` and `objectTypeA`, with corresponding names for B.

**Possible Duplicated Code** — `src/error/__tests__/printError-test.js:62–64,76–80`. Both blocks repeat `invariant(opA && opA.kind === Kind.OBJECT_TYPE_DEFINITION && opA.fields)` and `const fieldA = opA.fields[0]` with different suffixes. Any change to the checks must be made twice. A local `getFirstFieldType(document)` helper could validate and return the field type for both sources.

**Possible Duplicated Code with a test coverage regression** — `src/error/__tests__/GraphQLError-test.js:58`. The new `const original = new Error('original');` duplicates the setup at line 42. In Node, both tests now exercise the stack-copying branch at `src/error/GraphQLError.js:195`. Clear the second fixture’s stack and verify it is empty before wrapping the error so the test exercises the fallback.

## Spec

**Incorrect test migration** — `src/error/__tests__/GraphQLError-test.js:58` · “Enable Flow typings on errors tests”. `new Error('original')` already has a stack in Node. The test passes even if `GraphQLError` stops generating a stack for an original error that lacks one. Set `original.stack = ''` before constructing `GraphQLError` and assert that `e.stack` is a nonempty string.

**Partial typing fix** — `src/error/GraphQLError.js:25` · “Fix typing for Error constructor”. The declaration accepts `null` for `nodes`, but the implementation’s parameter at line 94 still excludes it. Flow checks the body under a narrower contract than callers receive. The runtime guard already handles `null`. Include `null` in both annotations, ideally through a shared type.

**Scope creep** — `src/jsutils/__tests__/inspect-test.js:7,31` · “Enable Flow typings on errors tests + Fix typing for Error constructor”. The `inspect` utility test switches to strict Flow and adds a suppression for `String.raw`. This change is independent of the error tests and constructor typing. Move the utility test migration to a separate change.

All 27 focused Mocha tests passed. The execution policy allowed focused Mocha tests only, so I did not run Flow.

**Standards (3 findings)** — The biggest issue is the duplicated fixture that removes fallback coverage. **Spec (3 findings)** — The biggest issue is that the test for an error without a stack passes without exercising stack generation.
