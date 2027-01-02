## Review: Enable Flow typings on errors tests + Fix typing for Error constructor (graphql/graphql-js#1582)

**Verdict: Request changes** — one small required fix (a test that no longer tests what its name says). Everything else is optional.

**Reviewed ref:** `review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd`, range `main...review-head` (merge-base `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after the test run.

### Context

The change switches four test files from `@noflow` to `@flow strict` and makes them type-check: AST fixtures are narrowed with `invariant(... kind === Kind.X)`, deliberately ill-typed errors get `: any`, and one `String.raw` template gets a `$FlowFixMe`. To let the tests keep passing `null` for `nodes`, the declared `GraphQLError` constructor type is widened with `| null`. The PR body is empty, so the commit title is the only statement of intent. Size is +48/−47 over 5 files — comfortably reviewable.

### Findings

Ordered by leverage. Finding 1 is a regression introduced by this change; findings 2–5 are optional. I found no pre-existing defects in the touched code worth reporting.

**1.** `src/error/__tests__/GraphQLError-test.js:57-64` — *regression introduced by this change* — The test `creates new stack if original error has no stack` no longer has an original error without a stack. The fixture changed from `{ message: 'original' }` to `new Error('original')`, which always carries a `stack` string in Node, so the constructor takes the `originalError && originalError.stack` branch (`src/error/GraphQLError.js:195`) instead of the fallback at line 201. The sibling test at lines 41-55 proves this: it builds the identical `new Error('original')` and asserts `e.stack` equals `original.stack`, and it passes. The remaining assertion, `expect(e.stack).to.be.a('string')`, is now satisfied by the copied stack, so this test is a weaker duplicate of the one above it. **Why it matters:** the case "truthy `originalError`, no `stack`" has lost its only coverage. If the guard at line 195 were reduced to `if (originalError)`, `stack` would be defined as `undefined` for such errors and nothing in this file would notice; with the old fixture the `to.be.a('string')` assertion would have caught it. (Reasoned from the code, not run — see Verification.) **Suggested fix:** keep the stack-less fixture and cast it, as this PR already does in `locatedError-test.js`: `const original: any = { message: 'original' };`. If an `Error` instance is preferred, remove its stack first (`const original = new Error('original'); delete original.stack;`) and add `expect(e.stack).to.not.equal(original.stack)`.

**2.** **Nit:** `src/error/GraphQLError.js:25` — The declared constructor now accepts `nodes?: $ReadOnlyArray<ASTNode> | ASTNode | void | null`, but the implementing function at line 94 still says `| void`. The runtime already handles `null` (`Array.isArray(null)` is false, then `nodes ? [nodes] : undefined`), so behaviour is correct; the two signatures just disagree now. **Why it matters:** the `declare class` and the function are meant to describe one constructor, and a reader comparing them has to work out which one is authoritative. **Suggested fix:** apply the same `| null` at line 94.

**3.** **Nit:** `src/jsutils/__tests__/inspect-test.js:31` — The new `// $FlowFixMe` has no reason attached. It matches the existing bare suppression on `String.raw` at `src/utilities/__tests__/schemaPrinter-test.js:178`, so it follows precedent, but the suppressions in `src/jsutils/` (`objectValues.js:15`, `isInteger.js:14`, `isFinite.js:14`) all name the Flow issue they work around. **Why it matters:** an unexplained suppression is hard to remove later because nobody knows what it was hiding. **Suggested fix:** either add the reason (Flow's typing of `String.raw` as a template tag), or drop the suppression by using a plain literal: `.to.equal('"\\""')`.

**4.** **Nit:** `src/error/__tests__/printError-test.js:62` — `opA` / `opB` (lines 62 and 76) hold `ObjectTypeDefinition` nodes, not operations; the invariant on the next line checks `Kind.OBJECT_TYPE_DEFINITION`. The rename of `sourceA`/`sourceB` to `docA`/`docB` in the same hunk is a real improvement; these two names undo part of it. **Suggested fix:** `typeA` / `typeB` (or `typeDefA` / `typeDefB`).

**5.** **Nit:** commit `7e39a122e` / PR description — The body is empty and the title joins two changes with "+". One of them widens the published Flow type of a public constructor (`GraphQLError` accepting `null` for `nodes`), which is the only non-test line in the diff. **Why it matters:** someone searching history for when `nodes` started accepting `null` will find it only under a title about test typings. **Suggested fix:** add one sentence to the body saying the constructor type now accepts `null` for `nodes` because the runtime already does.

### Axis notes

- **Correctness:** The type widening matches runtime behaviour, and no non-test caller in `src/` passes `null` for `nodes`, so nothing else depends on it. The re-based expectations in `GraphQLError-test.js` are right for the dedented shared source `"{\n  field\n}\n"`: `field` starts at offset 4 (line 2, column 3) and offset 6 is line 2, column 5; the tests confirm it. Finding 1 is the only correctness issue.
- **Readability:** Hoisting the repeated `Source`/`parse` setup to one module-level fixture removes four copies and reads better. The trade-off is that a parser failure now fails the file at load instead of failing individual tests, which I consider acceptable for a test file.
- **Architecture:** No new patterns or dependencies; `dedent` and `invariant` are the existing canonical helpers. The `: any` annotations in `locatedError-test.js` are justified, since those tests build errors that deliberately violate the declared `Error` shape.
- **Security:** Nothing applicable — test files plus one type annotation.
- **Performance:** Nothing applicable.

### Verification

- **Ran:** `./node_modules/.bin/mocha --require @babel/register --require @babel/polyfill` on the four changed test files at `7e39a12` — 27 passing, 0 failing.
- **Not run — Flow:** this review's allowance covers mocha only, so `flow check` was not executed. Since the purpose of the PR is to make these files type-check, that is the main gap in my verification; the author's CI (`npm run check`) is the evidence to rely on, and the packet records none.
- **Not run — ESLint and the full suite:** same allowance limit.
- **Condition-inversion experiment not performed:** the clone is read-only and a disposable copy was not permitted. The diff also adds no runtime condition to invert; its only non-test line is a type annotation. Finding 1 instead rests on the passing sibling test at lines 41-55, which shows the fixture takes the other branch.

### Dead code

None introduced. The `@noflow` pragmas were replaced, not left behind.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements
- [x] Edge cases handled
- [x] Error paths handled
- [ ] Tests cover the change adequately — finding 1: the no-stack case lost its coverage

#### Readability
- [x] Names are clear and consistent (nit: `opA`/`opB`)
- [x] Logic is straightforward
- [x] No unnecessary complexity

#### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size

#### Security
- [x] No secrets in code
- [x] Input validated at boundaries (not applicable)
- [x] No injection vulnerabilities
- [x] Auth checks in place (not applicable)
- [x] External data sources treated as untrusted (not applicable)

#### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

#### Verification
- [x] Tests pass — the four changed files, 27 passing at `7e39a12`
- [ ] Build succeeds — not verified; `flow check` and lint were outside the allowance
- [x] Manual verification done (not applicable)

#### Verdict
- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

**Merge recommendation:** Request changes. Restore a stack-less fixture in `creates new stack if original error has no stack` (finding 1), then this is ready to merge; the change otherwise improves code health by bringing four test files under Flow. Findings 2–5 are at the author's discretion.
