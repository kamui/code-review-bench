## Standards

**1. Abbreviated, misleading names.** Hard violation, low severity.
- **Where:** `src/error/__tests__/printError-test.js`, lines 52, 62–64, 66 and 76–78.
- **Rule:** `.github/CONTRIBUTING.md`, Coding Style: "Avd abbr wrds."
- **Why it matters:** the diff introduces `docA`/`docB` and `opA`/`opB`. `opA` and `opB` also mislead (possible *Mysterious Name*): "op" reads as "operation", but both are asserted to be `OBJECT_TYPE_DEFINITION`.
- **Fix:** rename to `documentA`/`documentB` and `typeDefinitionA`/`typeDefinitionB`.

**2. A test no longer does what its name says** (judgement call).
- **Where:** `src/error/__tests__/GraphQLError-test.js`, lines 57–64.
- **Problem:** in `'creates new stack if original error has no stack'`, `{ message: 'original' }` became `new Error('original')`, which has a stack. The test now takes the `originalError.stack` branch of the constructor, the same one the test at line 41 covers. The no-stack case it names is no longer exercised, and it still passes because it only checks that `e.stack` is a string.
- **Fix:** keep a real `Error` for Flow, but remove its stack, for example `const original: any = new Error('original'); original.stack = undefined;`. Then also assert that `e.stack` differs from `original.stack`.

**3. Constructor signatures are out of step** (judgement call, possible *Duplicated Code* drift).
- **Where:** `src/error/GraphQLError.js`, line 25 compared with line 94.
- **Problem:** the `declare class` constructor now accepts `null` for `nodes`, but the implementation's signature is still `$ReadOnlyArray<ASTNode> | ASTNode | void`. The runtime already handles `null`, so only the typing is inconsistent. A reader, or Flow checking the function body, is still told `null` can't arrive.
- **Fix:** add `| null` at line 94.

**4. Repeated setup in one test** (judgement call, possible *Duplicated Code*).
- **Where:** `src/error/__tests__/printError-test.js`, lines 52–80.
- **Code:** the diff adds this twice, once for A and once for B: `const opA = docA.definitions[0]; invariant(opA && opA.kind === Kind.OBJECT_TYPE_DEFINITION && opA.fields); const fieldA = opA.fields[0];`
- **Fix:** extract a local helper that takes the SDL body and source name and returns the first field's type. This would also settle finding 1.

## Spec

There is no originating issue and the PR body is empty, so the spec is the PR title and the identical commit message: "Enable Flow typings on errors tests + Fix typing for Error constructor". Both stated asks are delivered: all three files in `src/error/__tests__/` are now `@flow strict`, and the declared `GraphQLError` constructor now accepts `null` for `nodes`.

**(a) Missing or partial**

**1. Nit:** `src/error/GraphQLError.js:94`
- **Spec:** "Fix typing for Error constructor"
- **Issue:** only the `declare class` signature (line 25) gained `| null`. The implementation signature still reads `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void,`.
- **Why it matters:** the two signatures of the same constructor now disagree, even though the body handles `null` and the tests pass it.
- **Fix:** add `| null` on line 94 as well.

**(b) Scope creep**

**2. Low:** `src/jsutils/__tests__/inspect-test.js:7, 31`
- **Spec:** "Enable Flow typings on errors tests"
- **Issue:** this is a `jsutils` test, not an errors test. It is switched to `@flow strict` and gets a bare `// $FlowFixMe` with no explanation.
- **Why it matters:** it is an unannounced change, and the suppression hides whatever Flow reports on that line without saying why.
- **Fix:** move it to its own commit or mention it in the description, and add the reason to the suppression comment.

**(c) Implemented but wrong**

**3. Medium:** `src/error/__tests__/GraphQLError-test.js:57-64`
- **Spec:** "Enable Flow typings on errors tests"
- **Issue:** in `creates new stack if original error has no stack`, the fixture changed from `{ message: 'original' }` to `new Error('original')`, apparently to satisfy the `?Error` type. A real `Error` has a stack.
- **Why it matters:** the constructor now takes the `originalError.stack` branch, the same one covered by `uses the stack of an original error`. The test still passes, but no longer tests what its name says. The "original error without a stack" fallback loses this coverage, so adding types silently weakened the test.
- **Fix:** keep a stackless fixture and cast it, for example `const original: any = { message: 'original' };`.

---

**Verification notes:** both readers report that the `src/error` tests and `inspect-test.js` pass (27 passing). Each reader ran that selection, so it ran more than once, against the once-per-flag-set limit. The Spec reader also reports running `flow check` with 0 errors. That was outside the focused-test allowance, so treat it as extra information; no finding depends on it. ESLint and Prettier were not run. The clone's `git status` is clean.

**Summary:** Standards has 4 findings (1 hard violation, 3 judgement calls); the worst is the no-stack test that no longer exercises its case (#2). Spec has 3 findings; the worst is that same weakened test (#3, Medium).
