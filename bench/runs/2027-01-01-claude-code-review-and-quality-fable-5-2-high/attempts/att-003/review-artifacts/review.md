## Review: Enable Flow typings on errors tests + Fix typing for Error constructor (graphql/graphql-js#1582)

**Reviewed ref:** `review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd`, range `main...review-head` (merge-base `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before the test run and again after each command run against the clone.

**Verdict: Request changes** — one required fix, a one-line change to a test input. Everything else is optional.

### Context
- [x] I understand what this change does and why

The PR switches four test files from `@noflow` to `@flow strict` and adjusts them so they type-check. It also widens the declared `GraphQLError` constructor so `nodes` accepts `null`. There is no spec, issue or PR body; intent is taken from the title and the diff. Size is 5 files, +48 / −47, which is well within a single sitting.

### Findings

Ordered by leverage. Items 1-5 concern this change; item 6 is pre-existing.

1. `src/error/__tests__/GraphQLError-test.js:57-64` — regression introduced by this change. The test `creates new stack if original error has no stack` no longer passes an original error without a stack. Line 58 changed from `{ message: 'original' }` to `new Error('original')`, which has a stack, so the constructor takes the `originalError.stack` branch at `src/error/GraphQLError.js:195` and never reaches the `Error.captureStackTrace` fallback at line 201. A probe against the unmodified head shows `e.stack === original.stack` for the new input, and a freshly captured stack for the base input. The test is now a weaker copy of `uses the stack of an original error` (lines 41-55), and it is the only test in `src` that mentions a stackless original. Restore a stackless input: `const original = new Error('original'); delete original.stack;` reaches the fallback branch again in the probe, or keep the base object behind a cast, `({ message: 'original' }: any)`. I have not run Flow on either form.

2. **Optional:** `src/error/GraphQLError.js:25` — the declared constructor now accepts `null` for `nodes`, but the implementing function at line 94 still says `$ReadOnlyArray<ASTNode> | ASTNode | void`. The widening itself is right: lines 102-108 treat `null` like `undefined`, and `GraphQLError-test.js:91-92` asserts `nodes` is `undefined` after passing `null`. Mirror the change on line 94 so the two signatures agree, and consider `?($ReadOnlyArray<ASTNode> | ASTNode)` in both places to match the `?Source` style of the neighbouring parameters.

3. **Nit:** `src/jsutils/__tests__/inspect-test.js:31` — the new `// $FlowFixMe` carries no reason. It follows the bare precedent at `src/utilities/__tests__/schemaPrinter-test.js:178`, but the suppressions in `src/jsutils/*.js` each name the Flow issue they work around. Either add the reason (Flow's `String.raw` typing with a tagged template), or drop the suppression by writing the expectation as `'"\\""'`.

4. **Nit:** `src/error/__tests__/printError-test.js:62-64` and `76-78` — `opA` and `opB` hold `ObjectTypeDefinition` nodes (the invariant checks `Kind.OBJECT_TYPE_DEFINITION`), not operations. `typeDefA` / `typeDefB` would match what they are.

5. **Nit:** Change description — the PR body is empty and the single commit has only a title. The title covers two things (typing the tests, and widening the public constructor type) and says "errors tests" although `src/jsutils/__tests__/inspect-test.js` is also changed. One sentence on why `nodes` now admits `null` would let the public typing change stand alone in history.

6. **FYI** (pre-existing, not introduced by this change) `src/error/GraphQLError.js:29` and `:98` — the declared constructor and the implementing function already disagreed before this PR: `originalError?: ?Error` in the declaration versus `?Error & { +extensions: mixed }` in the function. Nothing checks one signature against the other, which is how the `nodes` difference above can slip in unnoticed.

### Correctness
- [x] Change matches spec/task requirements
- [x] Edge cases handled
- [x] Error paths handled
- [ ] Tests cover the change adequately — see finding 1

The rewritten expectations in `GraphQLError-test.js` are correct for the shared dedented source `{\n  field\n}\n`: `field` is at offset 4 (line 2, column 3), offset 6 is line 2, column 5, and the operation node is at offset 0. The tests confirm this. Hoisting the fixture to module scope removes four copies of the same setup and the nodes are never mutated, so sharing them is safe.

### Readability
- [ ] Names are clear and consistent — see finding 4
- [x] Logic is straightforward
- [x] No unnecessary complexity

### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size

The `invariant(node && node.kind === Kind.X)` refinements are the existing idiom for narrowing AST unions. The two `const e: any = new Error(...)` annotations in `locatedError-test.js` are confined to tests that deliberately attach ad-hoc properties to an `Error`, so I did not raise them. No dead code is left behind, and no dependencies are added or changed.

### Security
- [x] No secrets in code
- [x] Input validated at boundaries
- [x] No injection vulnerabilities
- [x] Auth checks in place
- [x] External data sources treated as untrusted

Not applicable in substance: the only non-test change is a Flow annotation, which is erased at build time.

### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints

Not applicable in substance: there is no runtime change outside tests.

### Verification
- [x] Tests pass — the four changed test files, run with the clone's mocha at the reviewed head: 27 passing, 0 failing
- [ ] Build succeeds — not verified
- [x] Manual verification done (if applicable) — a scratch probe outside the clone, run against the unmodified head, for finding 1

What was not verified:
- **Flow and ESLint were not run.** The execution allowance covers mocha only, so the PR's central claim, that these four files now type-check under `flow check` (flow-bin 0.86.0), is unconfirmed here. The same applies to the Flow-validity of the fixes suggested in finding 1 and to whether the `$FlowFixMe` in finding 3 is still needed.
- **The full test suite was not run**, only the four changed files.
- **The condition inversion experiment was not performed.** The task does not permit testing a disposable copy of the clone, and the clone itself is read-only. The change also adds no runtime condition to production code. Finding 1 therefore rests on the probe and on reading `GraphQLError.js:195-209`, not on a surviving mutant.
- The author's own verification story is unknown: the PR body is empty and the packet carries no CI record.

### Merge recommendation
- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

Fix the test input in finding 1, then this is ready to merge. The change otherwise improves code health: four test files gain type-checking and the constructor's declared type now matches what the implementation already accepts.
