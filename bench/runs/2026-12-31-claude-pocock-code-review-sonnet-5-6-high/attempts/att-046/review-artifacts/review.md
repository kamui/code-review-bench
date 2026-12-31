# Code review: `main...review-head` (graphql/graphql-js#3457)

One commit (`efdbbcfa`), one file changed. The only spec available is the commit title, "OverlappingFieldsCanBeMergedRule: simplify argument comparison". There is no issue text or requirements document, so the Spec axis reads it as "simpler code, same behaviour".

## Standards

No substantive violations. Two minor naming points, both judgement calls and neither blocking.

**1. Possible Mysterious Name: `inputObjectWithArgs` (judgement call)**
`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 641 and 649

The name suggests an input object that *has* arguments. It is actually a temporary object value node built *from* the field's arguments, so that `sortValueNode` and `print` can give a canonical string. A reader has to work that out from the body.

Suggested fix: rename it to something like `argumentsAsObjectValue`. A one-line comment saying why the node is built would also help.

**2. Abbreviated words: `args` and `argNode` (judgement call)**
`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 639 and 643–646

`.github/CONTRIBUTING.md`, "Coding Style", says "Avd abbr wrds." (avoid abbreviated words). Read strictly, both names break the rule. It carries little weight, because both are already common in the codebase (for example in `KnownArgumentNamesRule.ts`).

Suggested fix: optionally use `argumentNodes` and `argumentNode`. Leaving them as they are is reasonable.

No other baseline smells. Replacing `sameArguments` and `stringifyValue` with one `stringifyArguments` helper removes code and reuses `sortValueNode`.

## Spec

No missing requirements and no scope creep. One very minor edge case.

**1. Some distinct argument names can produce a false conflict (negligible, not blocking)**
`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 637–649 (compared at line 591); the sort is in `src/utilities/sortValueNode.ts`, lines 36–47

Spec line: "simplify argument comparison"

Arguments used to be matched by exact name. Now both lists are sorted with `naturalCompare` and the printed strings are compared. `naturalCompare` returns 0 for some different names, such as `a9007199254740992` and `a9007199254740993`, because the digit runs exceed double precision. The stable sort then keeps source order. As a result, `f(a9007199254740992: 1, a9007199254740993: 2)` compared with the same arguments reversed now reports "they have differing arguments", where the old code accepted it. This needs argument names with digit runs of about 16 or more, so it is unlikely in practice. I reproduced the new error on the head revision; the old behaviour follows from the removed exact-name lookup.

Suggested fix: leave it, or make `naturalCompare` compare digit runs without converting them to numbers.

Behaviour parity otherwise:
- A scratch test compared a copy of the old `sameArguments` logic with the new rule on 20,000 generated pairs with unique argument names, including reordered arguments. It found no differences.
- Results do differ for duplicate argument names: `(a: 1, a: 2)` against itself used to conflict and now does not, and `(a: 1, a: 1)` against `(a: 1, a: 2)` used to pass and now conflicts. This is not counted as a finding, because such documents are already invalid (from reading the code, `UniqueArgumentNames` rejects them).

## Checks run

The existing `OverlappingFieldsCanBeMergedRule-test.ts` passes (46 tests). The rest of the test suite was not run. Test execution left a Babel cache in the clone's `node_modules/.cache`; I removed it.

**Summary:** Standards: 2 findings, the worst being the unclear name `inputObjectWithArgs`. Spec: 1 finding, the negligible false conflict on argument names with very long digit runs.
