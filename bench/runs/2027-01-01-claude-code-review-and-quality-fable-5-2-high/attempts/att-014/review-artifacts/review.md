## Review: OverlappingFieldsCanBeMergedRule: simplify argument comparison (graphql/graphql-js#3457)

**Verdict: Request changes.** The rewrite is shorter and reads well, but it makes this validation rule 12x to 58x slower for the most common kind of overlapping field (no arguments) and about 3.3x slower for fields with arguments. That one regression is the review; the fix is small and keeps the simplification.

**Reviewed ref:** `review-head` at `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`, against merge-base `main` at `730d5af8e933235fd5aa312a00be465db0b8acf5`. `git status --short` was empty before and after every command, and `git rev-parse HEAD` matched the PR head.

### Context
- [x] I understand what this change does and why

One file, +15/−27. `sameArguments` and `stringifyValue` are replaced by `stringifyArguments`, which wraps a field's arguments in a synthetic `ObjectValueNode`, sorts it with `sortValueNode` and prints it; two fields agree when the strings are equal. No tests are added or changed.

### Findings

Ordered by leverage. The first is a regression introduced by this change and is required; the rest are optional.

#### 1. Required

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` (with `stringifyArguments` at lines 637-650) — **Regression: the argument comparison is 12x to 58x slower for fields without arguments and about 3.3x slower for fields with arguments.**

**Why it matters:** `findConflict` runs for every pair of fields that share a response name, and the argument check now serialises both fields on every call. Base returned after a length check for the common cases (no arguments, or a different argument count); head builds a synthetic object node, sorts it and runs the full printer twice per pair, with nothing cached between pairs. Measured per pair: no arguments about 10 ns → 4.9 µs, differing argument count 5 ns → 27.9 µs, one scalar argument 6.2 µs → 20.8 µs, three scalar arguments 26 µs → 56 µs.

End to end, running only this rule (base ms → head ms):

| Document | Size | Base | Head | Slowdown |
|---|---|---|---|---|
| 300 repeated no-arg fields | 603 B | 6.8 | 241.3 | 35x |
| 1000 repeated no-arg fields | 2,003 B | 46.1 | 2,685.3 | 58x |
| 300 repeated 1-arg fields | 2,403 B | 293.6 | 952.9 | 3.2x |
| 1000 repeated 1-arg fields | 8,003 B | 3,467.1 | 11,388.0 | 3.3x |
| 50 fragments sharing 30 no-arg fields | 6,940 B | 16.7 | 206.0 | 12x |

The quadratic pairing and the per-pair printing for fields with arguments already exist in base (pre-existing); the regression is that argument-less fields, which are the usual overlap (`id`, `__typename` repeated across fragments), now pay the printer cost too, and everything else pays about three times more. Validation runs on untrusted queries, so this also makes an existing cost-amplification input cheaper to build: a 2 KB query goes from 46 ms to 2.7 s in this rule. Absolute times come from Node v24.21.0 under the repository's Mocha and Babel loader; the ratios are the point.

**Suggested fix:** Restore the cheap exits before serialising, and serialise each field node at most once per validation run:

```ts
function sameArguments(node1: FieldNode, node2: FieldNode): boolean {
  const args1 = /* c8 ignore next */ node1.arguments ?? [];
  const args2 = /* c8 ignore next */ node2.arguments ?? [];
  if (args1.length !== args2.length) {
    return false;
  }
  if (args1.length === 0) {
    return true;
  }
  return stringifyArguments(node1) === stringifyArguments(node2);
}
```

Then memoise `stringifyArguments` per `FieldNode` (a `Map<FieldNode, string>` created in the rule and passed down like `cachedFieldsAndFragmentNames`). That keeps the single canonical-string comparison this change wants, and makes the with-arguments case cheaper than base (n prints instead of n² per response name).

#### 2. Optional

**Optional:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` — **The rewrite changes results for fields with duplicate argument names, with no test or mention.**

**Why it matters:** The change is titled a simplification, but it changes which documents get a "differing arguments" error when a field repeats an argument name. Base matched each argument of the first field to the first same-named argument of the second; head compares the whole sorted argument list. Confirmed by running both revisions of the rule:

- `{ b(x: 1, x: 2) b(x: 1, x: 2) }` — base reports a conflict between two identical fields; head reports none.
- `{ b(x: 1, x: 1) b(x: 1, y: 2) }` — base reports nothing; head reports a conflict.

Both documents are already rejected by `UniqueArgumentNamesRule`, and head's answers are the more defensible ones (symmetric, and identical fields no longer conflict), so this is not a defect. It is an unannounced change in error output for invalid documents, and no test pins either case.

**Suggested fix:** Add the two documents above as test cases in `src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts` so the new behaviour is deliberate, and mention the change in the commit body.

#### 3. Optional

**Optional:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:649` — **Argument names that `naturalCompare` treats as equal now produce a false "differing arguments" conflict (new exposure of a pre-existing comparator flaw).**

**Why it matters:** Top-level argument order is now normalised by `sortValueNode`, which sorts with `naturalCompare` (`src/utilities/sortValueNode.ts:45`). `naturalCompare` accumulates digit runs into a JavaScript number (`src/jsutils/naturalCompare.ts:20`), so two distinct names whose digit runs differ only beyond 2^53 compare as equal, and the stable sort then keeps source order. Result: `f(a9007199254740993: 1, a9007199254740992: 2)` and `f(a9007199254740992: 2, a9007199254740993: 1)` are the same call in a different argument order, yet head reports "differing arguments"; base accepted them because it matched arguments by exact name.

The comparator flaw is pre-existing, and base already shows the same false conflict for nested input-object field names (since #3455). What is new here is that argument names are exposed to it. It needs argument names with 16 or more digits, so practical impact is negligible.

**Suggested fix:** Canonicalisation only needs a total order, not a natural one: sort by plain code-unit comparison of the names, or fix `naturalCompare` so it never returns 0 for distinct strings. Restoring an exact-name lookup for top-level arguments (see the first finding) also removes the new exposure.

#### 4. Nit

**Nit:** commit `efdbbcfa` — **The description does not stand alone.**

**Why it matters:** The commit has a title and no body. "Simplify" reads as behaviour-preserving, but the change alters results for duplicate argument names and changes the cost profile of the rule. Someone searching history for either effect will not find it.

**Suggested fix:** Add a body saying that arguments are now compared as one sorted, printed object, that duplicate-argument documents are judged differently, and what the measured validation cost is after the fix for the first finding.

### Correctness
- [ ] Change matches spec/task requirements — it is presented as a simplification but changes results for duplicate argument names (finding 2)
- [ ] Edge cases handled — sort ties on argument names (finding 3)
- [x] Error paths handled — none in this change
- [ ] Tests cover the change adequately — no tests added; the changed behaviours in findings 2 and 3 are unpinned

Checked and ruled out: the printed form cannot collide for different argument lists (a string value containing `, c: 1` stays quoted and escaped, and names cannot contain separators); argument order and nested input-object field order are still ignored; `"x"` versus `"""x"""` and `1.0` versus `1` are reported as differing on both base and head (pre-existing, unchanged).

### Readability
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [x] No unnecessary complexity

The synthetic object node is a small trick, but the variable name `inputObjectWithArgs` explains it and it reuses the canonical `sortValueNode` helper rather than adding a second sorter.

### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it — two helpers and a name-matching loop become one helper
- [x] No feature logic in shared modules; file stays within a healthy size — 826 lines, 12 fewer than base

### Security
- [x] No secrets in code
- [x] Input validated at boundaries — not applicable
- [x] No injection vulnerabilities
- [x] Auth checks in place — not applicable
- [ ] External data sources treated as untrusted — the rule runs on untrusted queries and this change makes its worst case cheaper to trigger (finding 1)

### Performance
- [x] No N+1 patterns — not applicable
- [ ] No unbounded operations — printer work added inside the existing pairwise loop (finding 1)
- [x] Pagination on list endpoints — not applicable

### Verification
- [x] Tests pass — `./node_modules/.bin/mocha src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts src/utilities/__tests__/sortValueNode-test.ts`: 48 passing at the reviewed head
- [ ] Build succeeds — not run; `tsc`, lint and the full suite are outside this review's execution allowance
- [x] Manual verification done — scratch Mocha probes kept outside the clone compared base and head on 15 argument shapes and timed both revisions. The base revision of the rule was loaded in memory from `git show main:…`; nothing was written to the clone.

**Limitation — condition inversion not performed.** The skill asks for a mutation run (invert a condition the change adds, then run the suite). This task does not permit testing a modified copy of the code, so it was not done. By reading only: inverting the `!==` at line 591 should fail `identical fields with identical args` and the four `differing arguments` tests, so the happy path looks guarded; the behaviours in findings 2 and 3 have no test that would notice a change.

The author's own verification story is absent: the commit has no body, and no benchmark in `benchmark/` exercises overlapping fields, so the repository's benchmark run would not have shown finding 1.

### Dead code
None left behind. `sameArguments`, `stringifyValue` and the `ArgumentNode` and `ValueNode` imports are all removed, and the `FIXME` for issue 2203 moved with the code it describes.

### Verdict
- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

Merge once finding 1 is addressed. Findings 2 to 4 are at the author's discretion.
