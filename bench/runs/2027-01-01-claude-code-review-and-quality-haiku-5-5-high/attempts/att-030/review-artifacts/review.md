# Code Review: graphql/graphql-js#3457 — "OverlappingFieldsCanBeMergedRule: simplify argument comparison"

**Reviewed ref:** `review-head` = `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19` (matches the packet head; `git status --short` was empty before and after the runs).
**Range:** `main...review-head`, base `730d5af8e933235fd5aa312a00be465db0b8acf5`.
**Scope:** one file, `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts` (+15 / −27).

## Summary

The change replaces `sameArguments` and `stringifyValue` (a length check, a by-name lookup for each argument, and a pairwise value comparison) with `stringifyArguments`. That function wraps a field's arguments in a synthetic `ObjectValue` node, canonicalizes it with the existing `sortValueNode` utility, prints it, and compares the resulting strings.

For valid documents (unique argument names within a field) the two comparisons agree. Both compare the same multiset of `(name, canonicalized value)` pairs, and `sortValueNode` canonicalizes nested input objects and lists the same way the old code did. A field with no arguments yields `{}` on both sides, which compares equal. I found no correctness defect. The focused tests pass and the project type-checks.

## Five-axis review

1. **Correctness.** No defect. Equivalence is argued above and holds for valid documents. The edge case where argument names repeat in an invalid document behaves differently, and is reported as an FYI below.
2. **Readability & simplicity.** The change is net smaller. One part is indirect: a fabricated `ObjectValueNode` is built only to reuse `sortValueNode` and `print`. It is readable, but see the first nit.
3. **Architecture.** Fits the codebase. It reuses the existing canonicalizer (`sortValueNode`) rather than adding a new one, and removes a helper pair. No new dependency or module boundary is crossed.
4. **Security.** No concerns. The comparison is internal to validation and does not take in new external data.
5. **Performance.** Minor regression in the no-argument path, reported as a nit below. The old code returned early on length and never printed when both lists were empty. The new code always builds and prints both sides.

## Findings

**Nit:** The fabricated `ObjectValueNode` at `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:641` is an indirect way to canonicalize arguments. The code is correct, but a reader has to reason about a synthetic AST node that the parser never produces. A direct canonical form would be simpler, for example `args.map((arg) => arg.name.value + ': ' + print(sortValueNode(arg.value))).sort().join(', ')`. This is optional.

**Nit:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` now always calls `stringifyArguments` on both fields. Before, `sameArguments` returned early when both argument lists were empty, so no printing happened. Now every comparison of same-named fields prints two `{}` values. The cost per pair is small, and this runs only for fields that share a response name, so this is not a blocker. If you want to keep the old fast path, skip stringification when both argument lists are empty.

**FYI:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:637` changes behavior for invalid documents that repeat an argument name. The old code treated `f(a: 1, a: 1)` and `f(a: 1, b: 2)` as mergeable, since the lengths match and each name lookup succeeds. The new code reports "differing arguments" for them. The document is already invalid, and the separate `UniqueArgumentNames` rule reports the duplicate, so the extra error is arguably more accurate. No test covers this case. I reached this by reading the old and new code and did not execute it.

## Verification

- **Focused test run:** `./node_modules/.bin/mocha src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts` → 46 passing, 0 failing.
- **Type check:** `./node_modules/.bin/tsc --noEmit -p tsconfig.json` → no output (no errors).
- **Clone integrity:** the tree was unchanged after the runs, and HEAD is still `efdbbcfa`.
- **Test adequacy, by reading:** the existing tests cover the branches this change touches. Argument-count mismatch is covered by "different args, second adds an argument" (line 152) and "different args, second missing an argument" (line 170). Name mismatch is covered by "conflicting arg names" (line 206). Value mismatch is covered by "conflicting arg values" (line 188). Argument order is covered by "allows different order of args" (line 239). Input-object field order is covered by "allows different order of input object fields in arg values" (line 259).
- **Not run: condition inversion experiment.** The task does not explicitly permit mutating a disposable copy in the work directory, and the clone must not be changed. I did not run it, so the claim that the tests would catch a flipped comparison rests on reading, not on a mutation run.
- **Review workers:** none were started. The change is one file, so I reviewed it inline.

## Pre-existing (not reported as regressions)

- The `FIXME https://github.com/graphql/graphql-js/issues/2203` and `/* c8 ignore next */` on `fieldNode.arguments ?? []` predate this change. The change only moves them into the new function.

## Merge recommendation

**Approve.** The change is correct for valid documents, is covered by focused tests that pass, and type-checks. It reduces the comparison code. The two nits are optional, and the FYI is informational. No Critical or required changes.
