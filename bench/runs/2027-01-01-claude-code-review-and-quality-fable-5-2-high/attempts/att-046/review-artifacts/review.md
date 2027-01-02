## Review: OverlappingFieldsCanBeMergedRule: simplify argument comparison (graphql/graphql-js#3457)

**Verdict: Request changes.** The refactor is behaviour-preserving for ordinary documents, but it makes a quadratic validation path about 45× slower for the most common kind of field (one with no arguments), so a 2 KB query now takes about 3 s to validate instead of 68 ms.

**Reviewed ref:** `review-head` at `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`, against merge-base `main` at `730d5af8e933235fd5aa312a00be465db0b8acf5`. `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after every run.

### Context

The change replaces `sameArguments` (length check, per-name lookup, per-value `print(sortValueNode(...))`) with `stringifyArguments`, which wraps a field's arguments in a synthetic `ObjectValueNode`, sorts and prints it, and compares the two strings. It touches one file, +15/−27, and adds no tests.

### Findings

Ordered by leverage. Findings 1–3 are regressions from this change; finding 4 exists on the base.

**1. `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` (and `:637-650`) — Required. Regression: every compared field pair now pays for two `print` calls, even when neither field has arguments.**

`findConflict` runs once per pair of same-named fields in a selection set, so *n* repeats of a field cost *n*²/2 calls. On the base, two argument-less fields compared in about 14 ns (length check, empty `every`). On the head, each call allocates a synthetic object, sorts it and runs the visitor-based printer twice, at about 5 µs per pair. There is also no early exit any more: fields that differ in arity or in their first argument still stringify both sides in full.

Measured with the rule run alone through `validate`, one field repeated *k* times, best of two runs:

| Document | Pairs | Base | Head |
|---|---|---|---|
| `{ f f f … }` ×250 (0.5 KB) | 31,125 | 7 ms | 185 ms |
| same ×500 (1 KB) | 124,750 | 17 ms | 778 ms |
| same ×1000 (2 KB) | 499,500 | 68 ms | 3,065 ms |
| `{ g(a: 1, b: "x") … }` ×1000 (16 KB) | 499,500 | 5,294 ms | 14,044 ms |

Validation runs on untrusted query text, so this raises the cost an attacker can impose per kilobyte of request by roughly 45× for the no-argument case and 2.7× for the two-argument case.

Suggested fix: keep the new stringification but compute it once per `FieldNode` instead of once per pair, with a cache scoped to the rule invocation and threaded through like `cachedFieldsAndFragmentNames`. A memoised variant of the head (I used a `WeakMap<FieldNode, string>`) brought the ×1000 cases to 73 ms and 78 ms, which also removes the base's slowness in finding 4. At minimum, return early when both fields have no arguments.

**2. `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:649` — Consider: Regression: argument matching now depends on `naturalCompare` never tying, and it can tie.**

The base matched arguments by exact name. The head relies on `sortValueNode` putting both argument lists in the same order, but `naturalCompare` parses digit runs into a JS number, so two names that differ only beyond 2⁵³ compare as equal and keep their source order. Confirmed on the head:

```graphql
{
  f(a9007199254740993: 1, a9007199254740992: 2)
  f(a9007199254740992: 2, a9007199254740993: 1)
}
```

The base reports no error; the head reports `Fields "f" conflict because they have differing arguments`. The names are contrived, so this is unlikely in practice. The same tie already affects input-object field names on the base; this change extends it to top-level argument names.

Suggested fix: break ties in `sortFields` in `src/utilities/sortValueNode.ts` with a plain string comparison, which fixes both levels, or go back to matching arguments by name.

**3. `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` — FYI: Regression in name only: duplicate argument names are now compared differently, and no test pins either behaviour.**

The base used `find`, so it only ever looked at the first argument with a given name and its answer depended on which field came first. `{ f(a: 1, a: 1) f(a: 1, a: 2) }` gave no conflict on the base and one on the head; with the two fields swapped, both report a conflict. The head is symmetric and stricter, which is the better behaviour, and such documents are already rejected by `UniqueArgumentNamesRule` in the default rule set. It only shows as an extra error when this rule runs on a document with duplicate argument names. No action needed beyond mentioning it in the change description; a test would stop it drifting again.

**4. `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` — FYI: Pre-existing: fields that do have arguments were already printed once per pair on the base.**

The base's `stringifyValue` printed each argument value for every pair, so the 16 KB two-argument document above already took 5.3 s to validate before this change. This is not introduced here, but the per-field cache suggested in finding 1 fixes it in the same place (5,294 ms → 78 ms in the memoised variant).

### Five-axis summary

- **Correctness:** Equivalent to the base for documents without duplicate argument names. A sweep of 12,321 field pairs (argument lists of length 0–2 over two names and five values, including reordered input objects and variables) found 352 disagreements between old and new, all of them involving a duplicate argument name (finding 3). The one other divergence is the `naturalCompare` tie in finding 2.
- **Readability & simplicity:** The change is 12 lines shorter and removes one helper. Building a fake `ObjectValueNode` to reuse the printer is compact but non-obvious; a one-line comment saying why arguments are treated as an input object would help. Not a blocker.
- **Architecture:** Reuses the existing `sortValueNode` and `print` helpers rather than adding a near-duplicate, and the file shrinks (826 lines). No new dependencies or module coupling.
- **Security:** No input handling, secrets or auth involved. The only security-relevant effect is the higher validation cost on untrusted queries in finding 1.
- **Performance:** Finding 1 is the review.

### Tests and verification

- No tests were added or changed. The existing suite covers the behaviour the refactor must preserve: added, missing and conflicting arguments, conflicting names, reordered arguments and reordered input-object fields (`src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts:152-282`).
- I ran `OverlappingFieldsCanBeMergedRule-test.ts`, `sortValueNode-test.ts` and `validation-test.ts` with `./node_modules/.bin/mocha` on the reviewed ref: 56 passing.
- The figures above come from scratch mocha probes kept in the private work directory. They load the head's source through the repository's Babel register; the base rule was compiled in memory from `git show main:…`, and nothing was written to the clone. Absolute timings are from un-built source on this machine; the ratios are what matter.
- **Not done:** the condition-inversion (mutation) experiment. The task does not permit testing a disposable copy, and the clone must not be modified, so whether the suite would catch an inverted `!==` at line 591 is untested. From reading, the "identical fields with identical args" and "different args" cases would be expected to catch it.
- **Not run:** the full suite, `tsc`, lint and the build; only focused mocha runs were allowed, and Babel strips types without checking them. The new `ObjectValueNode` literal reads as type-correct against `src/language/ast.ts`. The repository's `benchmark/` directory has no case with repeated fields, so its existing benchmarks would not have shown finding 1.
- The commit has a title only, with no description of the behaviour or cost change.

### Dead code

None left behind. `sameArguments`, `stringifyValue` and the `ArgumentNode` / `ValueNode` imports were removed with their last uses.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements
- [ ] Edge cases handled — `naturalCompare` ties (finding 2)
- [x] Error paths handled
- [x] Tests cover the change adequately — by existing tests; mutation check not performed

#### Readability
- [x] Names are clear and consistent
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
- [x] Input validated at boundaries
- [x] No injection vulnerabilities
- [x] Auth checks in place — not applicable
- [x] External data sources treated as untrusted

#### Performance
- [x] No N+1 patterns
- [ ] No unbounded operations — per-pair printing on a quadratic path (finding 1)
- [x] Pagination on list endpoints — not applicable

#### Verification
- [x] Tests pass — focused runs only, 56 passing
- [ ] Build succeeds — not run
- [x] Manual verification done — equivalence sweep and base/head timing

#### Verdict
- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

Merge recommendation: do not merge as is. Cache the stringified arguments per field node (or at least short-circuit the no-argument case), then this is a clean simplification worth taking.
