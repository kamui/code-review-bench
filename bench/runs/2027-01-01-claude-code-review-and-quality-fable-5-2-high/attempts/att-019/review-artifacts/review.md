## Review: Enable Flow typings on errors tests + Fix typing for Error constructor (graphql/graphql-js#1582)

**Verdict: Request changes** — one required fix (a test that no longer tests what its name says); everything else is optional.

**Reviewed ref:** `review-head` at `7e39a122eea9292eeffa6905ffdf8a60c5161cfd`, range `main...review-head` (merge-base `5384d218539dbb6bb39b25e0b7a5dcdd69ad8a11`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after the runs below.

### Context

- [x] I understand what this change does and why

The change switches four test files from `@noflow` to `@flow strict` and adjusts them until they type-check. To let tests keep passing `null` for `nodes`, it widens the declared `GraphQLError` constructor parameter to accept `null`. The PR body is empty, so the title is the only statement of intent. There is no runtime change: the only non-test edit is inside a `declare class`.

### Findings

All findings are regressions or additions from this change; I found no pre-existing defects in the base worth reporting.

#### 1. Required — `src/error/__tests__/GraphQLError-test.js:57-64`

The test `creates new stack if original error has no stack` no longer tests that case. Its fixture changed from `{ message: 'original' }` (no `stack`) to `new Error('original')`, which always has one.

- **Why it matters:** The test now takes the same stack-reuse branch at `src/error/GraphQLError.js:195` as the test above it (`uses the stack of an original error`), with a weaker assertion. Nothing covers an `originalError` that lacks a stack any more, so the `&& originalError.stack` guard could be dropped without any test failing.
- **Evidence:** A scratch probe against the unmodified checkout shows the head fixture gives `e.stack === original.stack`, while the base fixture gives a freshly captured stack. No other test in `src/**/__tests__` passes a stack-less `originalError`.
- **Suggested fix:** Keep the stack-less fixture and satisfy Flow with a cast, as this PR already does in `locatedError-test.js`:
  ```js
  const original: any = { message: 'original' };
  ```
  Alternatively, keep a real `Error` and strip the stack with `Object.defineProperty(original, 'stack', { value: undefined })`. Either way, add `expect(e.stack).to.not.equal(original.stack)` so the test cannot fall back to the reuse branch unnoticed.

#### 2. Optional: — `src/error/GraphQLError.js:25`

The `declare class` constructor now accepts `null` for `nodes`, but the implementation signature at `src/error/GraphQLError.js:94` still reads `$ReadOnlyArray<ASTNode> | ASTNode | void`.

- **Why it matters:** The two signatures sit 70 lines apart and now disagree on the parameter this PR is about. The runtime does handle `null` (probe: `new GraphQLError('msg', null)` gives `nodes`, `locations`, `positions` and `source` all `undefined`), so this is a consistency issue, not a bug. The declaration is also the public type, since it ships in the `.js.flow` files; widening an input is backwards compatible.
- **Suggested fix:** Update line 94 to match. Consider writing both as `nodes?: ?($ReadOnlyArray<ASTNode> | ASTNode)`, or `... | void | null` on both, so they match the `?Source` / `?$ReadOnlyArray<number>` style of the neighbouring parameters.

#### 3. Nit: — `src/jsutils/__tests__/inspect-test.js:31`

The new `// $FlowFixMe` has no reason attached.

- **Why it matters:** A bare suppression hides every Flow error on the next line, including future ones, and a reader cannot tell when it is safe to remove. The cause appears to be that Flow 0.86's built-in `String.raw` signatures (`raw(templateString: string)` and `raw(callSite: $Shape<{raw: string}>, ...)`) do not accept tagged-template use.
- **Suggested fix:** State the reason, e.g. `// $FlowFixMe: Flow's libdef for String.raw doesn't support tagged templates`. Or drop the suppression by writing the expectation as a plain literal: `'"\\""'`.

#### 4. Nit: — `src/error/__tests__/printError-test.js:62`

`opA` and `opB` (lines 62 and 76) hold `ObjectTypeDefinition` nodes, not operations.

- **Why it matters:** The name reads as "operation", and the `invariant` on the next line immediately contradicts it with `Kind.OBJECT_TYPE_DEFINITION`. The `sourceA` → `docA` rename in the same hunk fixed exactly this kind of mismatch.
- **Suggested fix:** Rename to `typeA` / `typeB`, or `typeDefA` / `typeDefB`.

#### 5. Nit: — change description

The PR body is empty, and the title covers two things joined by "+".

- **Why it matters:** The title does not mention the `inspect-test.js` change, which is outside `src/error`, or that the public constructor type was widened. The fixture swap in finding 1 was not called out either, which is how it slipped through.
- **Suggested fix:** Add one or two lines to the body: which files moved to `@flow strict`, that `nodes` now accepts `null` in the declared type and why, and any test whose fixture changed meaning.

### Correctness

- [x] Change matches spec/task requirements
- [x] Edge cases handled
- [x] Error paths handled (no runtime change)
- [ ] Tests cover the change adequately — see finding 1

The rewritten expectations are right for the new shared fixture: after `dedent`, the source is `{\n  field\n}\n`, so `field` starts at offset 4 (line 2, column 3), offset 6 is line 2, column 5, and the operation starts at offset 0. The shared module-level `source` / `operationNode` / `fieldNode` replace five duplicated parse blocks, which is a real simplification.

### Readability

- [ ] Names are clear and consistent — see finding 4
- [x] Logic is straightforward
- [x] No unnecessary complexity

### Architecture

- [x] Follows existing patterns (`invariant` + `Kind` refinement matches `getOperationRootType-test.js`)
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it
- [x] No feature logic in shared modules; file stays within a healthy size

The two `const e: any = new Error(...)` casts in `locatedError-test.js` are justified: those tests deliberately attach non-`Error` properties to exercise duck typing. See finding 2 for the one type-boundary inconsistency.

### Security

- [x] No secrets in code
- [x] Input validated at boundaries (not applicable)
- [x] No injection vulnerabilities
- [x] Auth checks in place (not applicable)
- [x] External data sources treated as untrusted (not applicable)

Test files and one type declaration only; no security surface.

### Performance

- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

No runtime code changed.

### Verification

- [x] Tests pass — the four changed test files, 27 passing, on the clean head above
- [ ] Build succeeds — not verified
- [x] Manual verification done — scratch probe for findings 1 and 2, run against the unmodified checkout

Limitations:

- **`flow check` was not run.** It is the primary verification for a PR whose purpose is enabling Flow, but the execution allowance for this review covers mocha only. Whether the four files type-check under Flow 0.86 is unconfirmed here, and the author states no verification story.
- **`eslint` and the full suite were not run**, for the same reason; only the four changed test files were executed.
- **The condition-inversion experiment was not performed.** It needs a mutated copy of the source, and this task does not explicitly permit testing a disposable copy; the clone is read-only. The change also adds no runtime condition to invert. The mutation in finding 1 (dropping `&& originalError.stack`) is therefore argued from the probe and a read of the tests, not from a mutated run.

### Dead code

None identified. The removed per-test `source` / `ast` locals are fully replaced by the module-level fixture.

### Verdict

- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

Merge recommendation: fix finding 1 (a one-line fixture change plus one assertion), then merge. Findings 2–5 are at the author's discretion. The Flow enablement itself is a clear improvement, provided `flow check` is green on the author's side.
