## Review: OverlappingFieldsCanBeMergedRule: simplify argument comparison

### Context

GraphQL.js #3457 replaces exact argument-name lookup with comparison of two sorted, printed input objects. Argument order must remain irrelevant.

### Correctness

**src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:649** — Preserve order independence when distinct argument names sort equally. For a field accepting both arguments, `f(a9007199254740992: 1, a9007199254740993: 2)` and `f(a9007199254740993: 2, a9007199254740992: 1)` now conflict. `naturalCompare` rounds both numeric suffixes to the same JavaScript number. Stable sorting preserves the two different source orders, so the printed strings differ. The base matched argument names exactly. The comparator issue already affected input objects, and this change extends it to top-level arguments. Break ties in `sortFields` with an exact string comparison and add this reversed-order case to the rule tests.

### Readability

`stringifyArguments` makes the comparison easy to follow and keeps the missing-arguments fallback beside the conversion.

### Architecture

Reusing `sortValueNode` removes the separate matching loop and keeps the conversion local to the rule. I found no orphaned helpers or new dependencies.

### Security

The rule uses the existing AST printer for internal comparison. I found no new injection or data exposure path.

### Performance

**Consider:** **src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591** — Return a constant string from `stringifyArguments` when `args.length === 0`. For n occurrences of the same argument-free field in one selection set, the pairwise loop now constructs, sorts and prints n(n−1) empty objects. The base skipped printing for empty lists.

### Verification

I verified a clean `review-head` at `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19` before testing and again afterward. The merge-base matched `main` at `730d5af8e933235fd5aa312a00be465db0b8acf5`.

All 46 rule tests passed, including reordered arguments and input object fields. All 521 validation tests passed. I traced the numeric tie by inspection. The execution policy excluded a build and gave no explicit permission to test a disposable copy, so I skipped the condition inversion experiment.

### Verdict

**Request changes** — Fix the false conflict for reordered arguments before merging.
