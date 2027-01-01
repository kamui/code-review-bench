# Code review: `main...review-head` (commit 7e39a122e)

Fixed point: `main` (5384d218). Head: `review-head` (7e39a122e). Diff: 5 files, +48 / −47. Commits: 1.

## Standards

Sources read at `main`: `.github/CONTRIBUTING.md`, `README.md`, `src/error/README.md`, `src/jsutils/README.md`. Tooling-enforced items (Prettier, line length, quotes, ESLint/Flow config) are skipped.

### Documented-standard findings

**1. Abbreviated names in new test code: hard violation (documented rule)**
- **File:** `src/error/__tests__/printError-test.js`, lines 52–83 (first line of the block: 52)
- **Standard:** `.github/CONTRIBUTING.md`, Coding Style: "Avd abbr wrds" (avoid abbreviated words).
- **Finding:** The diff adds `docA`, `docB`, `opA`, `opB`, `fieldA`, `fieldB`. The rename from `sourceA` to `docA` also goes from a name that was already misleading to an abbreviation. `docA`/`opA`/`opB` are abbreviations, so the change breaks the documented rule.
- **Fix:** Use full words, for example `documentA`/`documentB`, `typeDefinitionA`/`typeDefinitionB`, and `fieldA`/`fieldB`.

**2. Possible API-doc or test gap for the signature change: no breach found**
- **File:** `src/error/GraphQLError.js`, line 25.
- **Standard:** `.github/CONTRIBUTING.md`: "If you've changed APIs, update any relevant documentation or tests."
- **Finding:** The declared `nodes` type now also accepts `null`. No breach found. Runtime already accepts `null`, and `GraphQLError-test.js` already covers it (`new GraphQLError('msg', null, null, null, null, original)`). No API doc in `src/error/README.md` describes the constructor.

**3. `src/error/README.md` and `src/jsutils/README.md`: no breach found**
- The test imports use the default exports of `jsutils` utilities, as the jsutils README requires. No new utility files were added.

### Baseline smells

**4. Duplicated Code: judgement call**
- **File:** `src/error/__tests__/printError-test.js`, lines 52–64 and 66–78 (first line: 52).
- **Hunk:** Both blocks repeat `parse(new Source(...))` → `definitions[0]` → `invariant(op && op.kind === Kind.OBJECT_TYPE_DEFINITION && op.fields)` → `fields[0]`.
- **Fix:** Add a small local helper, for example `getFirstFieldNode(text, name)`, and call it from both sites.

**5. Mysterious Name: judgement call**
- **File:** `src/error/__tests__/printError-test.js`, line 62 (`const opA = docA.definitions[0];`), and line 76 (`opB`).
- **Finding:** `opA` holds an `ObjectTypeDefinition`, not an operation, so "op" is misleading. Same issue applies to `opB`.
- **Fix:** Rename to `typeDefinitionA` and `typeDefinitionB`. This also fixes finding 1 for these names.

**6. Data Clumps, Feature Envy, Shotgun Surgery, Repeated Switches, Primitive Obsession, Speculative Generality, Middle Man, Refused Bequest, Divergent Change: none found**
- The five-file change is one logical step (enabling Flow on the errors tests), so it is not Shotgun Surgery.
- Hoisting the fixture in `GraphQLError-test.js` (lines 17–26) to module scope is a reasonable single shared fixture.

**7. Message Chains: not worth flagging**
- `GraphQLError-test.js` line 25 (`operationNode.selectionSet.selections[0]`) is a short navigation in fixture setup. Not worth changing.

### Minor notes (judgement, not standards breaches)

- **`src/jsutils/__tests__/inspect-test.js`, line 31:** `// $FlowFixMe` has no reason comment. No documented standard requires one, but `main` attaches a reason to the suppressions in `src/jsutils/isFinite.js:14`, `isInteger.js:14`, and `objectValues.js:15`. Fix: add a short reason after `$FlowFixMe`, or type the case so no suppression is needed.
- **`src/error/__tests__/locatedError-test.js`, lines 29 and 41:** `const e: any = new Error(...)` weakens Flow inside a file that is now `@flow strict`. No documented rule forbids it. Fix: type `e` as a struct with the extra fields, or use a narrower type, if you want the strictness to mean something.

## Spec

No spec available. The pull-request body is empty and no originating issue is referenced, so the Spec reader was skipped.

## Summary

- Standards: 5 findings (1 hard violation, 4 judgement calls). Worst within Standards: finding 1, abbreviated names in new test code, a documented-rule breach.
- Spec: skipped (no spec available), 0 findings.
