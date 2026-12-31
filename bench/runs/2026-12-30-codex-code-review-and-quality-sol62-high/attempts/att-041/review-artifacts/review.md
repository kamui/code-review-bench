## Review: OverlappingFieldsCanBeMergedRule: simplify argument comparison

### Context

PR #3457 replaces per-argument lookup with a comparison of two sorted, printed input objects. I reviewed the local `main...review-head` range. The merge-base was `730d5af8e933235fd5aa312a00be465db0b8acf5` and the clean `review-head` was `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`.

### Correctness

**src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:649 — Preserve argument order independence for long numeric suffixes.** The previous lookup matched argument names exactly. The new `sortValueNode` call uses `naturalCompare`, which accumulates digit sequences in a JavaScript `number`. The valid names `a100000000000000000000` and `a100000000000000000001` round to the same numeric value and have equal length. Stable sorting keeps them in source order, so reversing those arguments while preserving their values produces different strings and a false field conflict. This limitation already affected nested input objects in `main`. The regression extends it to top-level arguments.

Break ties between distinct names with an exact lexical comparison in `sortFields` and add a reversed-order case with these names to `allows different order of args`.

### Readability

The helper makes the comparison easy to follow and keeps the fallback for omitted arguments beside the conversion.

### Architecture

The rule reuses the existing value sorter and printer. It removes the separate argument search and value helper without leaving orphaned code or adding dependencies.

### Security

The rule processes parsed AST nodes through the existing printer. I found no new injection path or change to trust boundaries.

### Performance

Sorting replaces quadratic name searches for matching argument sets. Both fields now incur object allocation and printing on every comparison, including empty arguments and mismatched counts. I did not benchmark the trade-off.

### Verification

I verified the clean checkout and HEAD before and after testing. All 61 focused Mocha tests passed across `OverlappingFieldsCanBeMergedRule`, `UniqueArgumentNamesRule`, and `sortValueNode`. The existing order test uses `a` and `b`. I traced the numeric case statically. The execution policy allowed focused tests only and gave no explicit permission to test a disposable copy, so I skipped condition inversion. The packet supplied no build or manual test results.

### Verdict

**Request changes** — Fix the false conflict and cover it with a regression test before merging.
