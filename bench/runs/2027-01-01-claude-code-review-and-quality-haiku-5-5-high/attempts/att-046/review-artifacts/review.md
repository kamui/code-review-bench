# Code review: graphql/graphql-js PR #3457

**Reviewed ref:** `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19` (local `review-head`), committed range `main...review-head`, merge-base `730d5af8e933235fd5aa312a00be465db0b8acf5`. The checkout was clean before and after the review (`git status --short` empty, `HEAD` matches the packet head).

**Verdict: Approve. Recommendation: merge.** The change is a small simplification with no behavior change for valid documents. The only observable difference is for invalid documents with duplicate argument names (finding 1).

## Scope

One file: `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts` (+15 / −27). `sameArguments` and `stringifyValue` are replaced by one helper, `stringifyArguments(fieldNode)`. It builds a synthetic object value from the field's arguments, runs `sortValueNode`, prints the result, and the conflict check becomes a single string comparison.

## Five-axis assessment

- **Correctness:** For valid documents the result is unchanged. Argument names are unique, so sorting by name and comparing printed forms matches the old name-matched, per-value comparison. `sortValueNode` already normalizes input-object fields and list elements recursively. An argument-count mismatch still yields a difference. The focused suite passes: 46 of 46 (details below).
- **Readability & simplicity:** Net simplification. Two helpers become one, and the `FIXME` / `c8 ignore` comment moves to a single place. The synthetic `ObjectValueNode` is a slightly indirect way to sort and print (finding 2).
- **Architecture:** Reuses the canonical `sortValueNode` and `print` utilities. No new module boundaries or dependencies.
- **Security:** No new input handling or trust boundary. Nothing to flag.
- **Performance:** Each comparison now always builds and prints both argument lists. The old code could stop early on an argument-count mismatch. The cost applies per pair of same-response-name fields. I did not measure it, but I expect it to be negligible. No finding.

## Findings

Ordered by leverage. No finding is a merge blocker.

1. **FYI:** `OverlappingFieldsCanBeMergedRule.ts:591`: For invalid documents with duplicate argument names, the rule's result changes. `{ f(a: "x", a: "x") f(a: "x", a: "y") }` produces no conflict on `main` but reports `differing arguments` on this head. The old per-name match only compared each argument with the first same-named argument. The document is already invalid (UniqueArgumentNames reports it), so this adds a redundant error and does not affect valid input. No action needed.

2. **Optional:** `OverlappingFieldsCanBeMergedRule.ts:637` (lines 637–650): `stringifyArguments` builds a synthetic `ObjectValueNode` only so it can reuse `sortValueNode` and `print`. It works and reuses the canonical helper. Sorting the argument list by name and printing `name: value` pairs directly would avoid fabricating an AST node. Optional.

3. **Consider:** `src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts:239`: No test covers duplicate argument names, which is the one input whose result changes. No test covers argument order inside nested list-of-object values either, though `sortValueNode` handles that. A test for each would pin the intended behavior.

4. **Pre-existing:** `OverlappingFieldsCanBeMergedRule.ts:591`: A block string and a regular string with the same value print differently, so `f(a: "x")` and `f(a: """x""")` are reported as `differing arguments`. I reproduced this on `main` (scratch copy), so the change does not introduce it. Fixing it would mean comparing parsed values rather than printed syntax. That is out of scope for this PR.

## Verification

- **Focused tests:** `./node_modules/.bin/mocha src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts` → 46 passing, exit 0.
- **Behavior comparison:** Three probe documents were run against `head` and against a scratch `git archive main` copy in the work directory. The results are in findings 1 and 4. Equal-argument reordering (`f(a: "x", b: 1)` vs `f(b: 1, a: "x")`) is accepted on both.
- **Not run:** the full test suite, and a `tsc` type check. `ts-register` transpiles without type-checking, and a full build is outside the focused-test allowance.
- **Condition inversion experiment: not performed.** The task does not explicitly permit mutating a disposable copy, so I did not invert any condition. This is a limitation of the review, not evidence that the tests are sufficient. Finding 3 lists the gaps that the experiment would have checked.
