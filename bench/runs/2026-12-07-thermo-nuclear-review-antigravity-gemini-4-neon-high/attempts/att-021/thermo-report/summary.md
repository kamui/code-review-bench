# Thermo Nuclear Review — `graphql/graphql-js#1582`

**Scope:** `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11..7e39a122eea9292eeffa6905ffdf8a60c5161cfd` (`main...review-head`), covering:
- `src/error/GraphQLError.js`
- `src/error/__tests__/GraphQLError-test.js`
- `src/error/__tests__/locatedError-test.js`
- `src/error/__tests__/printError-test.js`
- `src/jsutils/__tests__/inspect-test.js`

**Verification run:**
- Mocha tests on all four changed test files passed (27 passing).
- `./node_modules/.bin/flow check` passed (`Found 0 errors`).
- `./node_modules/.bin/eslint --report-unused-disable-directives` on all five changed files passed with 0 errors.
- No security vulnerabilities, feature-gate leaks, or devex regressions were introduced; the only production file modified (`src/error/GraphQLError.js`) changes a Flow `declare class` parameter type that is stripped at build time and contravariantly widens the accepted `nodes` argument to allow `null`.

---

## Findings

### 1. Stackless `originalError` test no longer tests a stackless error

- **Priority:** Medium
- **Location:** `src/error/__tests__/GraphQLError-test.js`, lines 57–64 (changed at line 58)
- **Evidence:** To satisfy `@flow strict` (where `GraphQLError` types `originalError?: ?Error`), line 58 of `src/error/__tests__/GraphQLError-test.js` changed `const original = { message: 'original' };` to `const original = new Error('original');` inside `it('creates new stack if original error has no stack', ...)`. Unlike the previous plain object literal, `new Error('original')` immediately populates `original.stack` with a non-empty stack trace string upon construction, and the test never deletes or clears `original.stack`. Tracing `new GraphQLError('msg', null, null, null, null, original)` into `src/error/GraphQLError.js` lines 195–209 shows that `if (originalError && originalError.stack)` now evaluates to `true`, so `GraphQLError` copies `original.stack` onto `this.stack` instead of taking the `else if (Error.captureStackTrace)` fallback branch. Running this exact setup directly against `src/error/GraphQLError.js` confirmed `originalHasStack: true`, `e.stack === original.stack` (`sameStack: true`), and `Error.captureStackTrace` is never invoked (`captureStackTraceCalled: false`).
- **Failure / Impact:** The test silently passes only because `expect(e.stack).to.be.a('string')` is satisfied by the reused `original.stack`, turning it into a weaker duplicate of the preceding `'uses the stack of an original error'` test (lines 41–55). Searching `src/` confirms no other test passes an `originalError` without a `.stack`, so the PR silently eliminates all test coverage for generating a new stack trace when `originalError` lacks one; a regression dropping `&& originalError.stack` at `src/error/GraphQLError.js:195` would no longer be caught. To preserve the test under `@flow strict`, `original` needs its stack unset/removed (e.g., deleting or clearing `original.stack` or typing a stackless error-like object via `any` / `$DisableFlowOnNegativeTest`) and asserting `e.stack` is a non-empty string distinct from `original.stack`.

### 2. `GraphQLError` implementation parameter `nodes` omits `| null` added to `declare class` constructor

- **Priority:** Low
- **Location:** `src/error/GraphQLError.js`, line 94 (diverging from the changed line 25)
- **Evidence:** The PR updated the `declare class GraphQLError` constructor parameter at `src/error/GraphQLError.js:25` from `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void` to `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void | null`, but left the paired `export function GraphQLError` parameter at `src/error/GraphQLError.js:94` as `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void`. In this file's dual-declaration pattern, Flow checks external callers against `declare class GraphQLError` (allowing `new GraphQLError('msg', null, ...)` in the updated tests) while checking the constructor body (lines 101–210) against `export function GraphQLError` (lines 93–99, as evidenced by line 98 adding `& { +extensions: mixed }` so line 142 `originalError.extensions` typechecks). Every other nullable optional parameter (`source`, `positions`, `path`, `extensions`) matches between lines 26–30 and lines 95–99; `nodes` is now the only nullable parameter out of sync.
- **Failure / Impact:** Because Flow checks the body of `export function GraphQLError` under the assumption that `nodes` cannot be `null`, internal Flow typechecking of `GraphQLError` is unsound with respect to its declared public constructor. Currently lines 102–108 handle `null` safely at runtime (`Array.isArray(null)` is `false` and `null ? [nodes] : undefined` evaluates to `undefined`), so there is no immediate runtime breakage, but any future edit inside `GraphQLError` that relies on Flow's non-null typing of `nodes` (such as checking `nodes !== undefined` instead of truthiness) will pass Flow while failing at runtime when callers pass `null`.

---

## Checked Without Findings

- `src/error/__tests__/GraphQLError-test.js` (remaining hunks): Hoisting the `dedent`-formatted `source`, `ast`, `operationNode`, and `fieldNode` fixtures is safe (never mutated by `GraphQLError`), and the updated character positions (`4`, `6`) and locations (`line: 2, column: 3` and `line: 2, column: 5`) match `dedent`'s output `"{\n  field\n}\n"`. Passing `'str'` in `'is a class and is a subclass of Error'` preserves the `instanceof` assertions while satisfying `message: string`.
- `src/error/__tests__/locatedError-test.js`: Enabling `@flow strict` and annotating the two synthetic test errors as `any` introduces no runtime or behavioral change.
- `src/error/__tests__/printError-test.js`: Enabling `@flow strict` and narrowing `docA`/`docB` AST nodes via `invariant` preserves identical inputs and expected formatted error output.
- `src/jsutils/__tests__/inspect-test.js`: Enabling `@flow strict` and adding `// $FlowFixMe` for the Flow 0.86 `String.raw` tagged-template libdef issue (consistent with `src/utilities/__tests__/schemaPrinter-test.js:178`) introduces no runtime change.
