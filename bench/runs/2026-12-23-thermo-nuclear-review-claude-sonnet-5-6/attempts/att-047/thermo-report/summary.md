# Thermo nuclear review: graphql/graphql-js#3457

Range: `730d5af8..efdbbcfa`, one file, `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`.

There is one actionable finding, a performance regression with denial-of-service impact. I found no feature-gate leak or developer-workflow break in the diff.

## Finding 1

### [High] Argument comparison now runs two full AST prints per field pair, slowing validation of repeated argument-less fields by about 16–46×

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` and `:637-650`

`findConflict` now calls `stringifyArguments(node1) !== stringifyArguments(node2)`. Each call builds a synthetic `ObjectValueNode`, sorts it and runs `print()` on it, even when the field has no arguments. The removed `sameArguments` compared lengths first, and for two argument-less fields it did no printing or allocation.

`findConflict` runs for every pair of same-named fields whose parent types are not mutually exclusive, so the number of calls grows with the square of the repetition count. Each `print()` is costly at this revision. `visit()` builds an enter/leave map over every `Kind` on each call (`src/language/visitor.ts:185`). It also evaluates `inspect(node)` for each node it visits, because the `devAssert` message is built eagerly (`src/language/visitor.ts:253`).

Measured slowdown was about 16–46× for argument-less fields and about 2.5–3× for fields with two arguments. I ran `validate()` with only this rule, comparing the base and head versions of the file under the repository's Mocha and Babel loader:

| Query | Base | Head |
|---|---|---|
| `a` repeated 500 times | 0.07–0.13 s | 2.1–2.5 s |
| `a` repeated 1000 times (about 2 KB) | 0.17–0.20 s | 7.4–7.6 s |
| `a` repeated 2000 times | 1.1 s | 23.8 s |
| `a` repeated 4000 times (about 8 KB) | 3.6 s | 97.7 s |
| `f(x: 1, y: 2)` repeated 500 times | 4.6 s | 11.3 s |
| `f(x: 1, y: 2)` repeated 1000 times | 15.5 s | 46.1 s |

**Impact:** This rule is in `specifiedRules`, so a default `validate()` call runs it on client-supplied documents. A small query of repeated fields now blocks the event loop many times longer than before. Legitimate large documents that repeat fields, directly or through fragments, also validate much more slowly. The quadratic pairing existed before this change. What the change adds is a much larger cost for each pair. The times come from the test loader rather than a built package, so read them as a base-to-head comparison and not as production latency.

**Remedy direction:** Returning `''` early from `stringifyArguments` when there are no arguments brought the argument-less case back to roughly base level in a scratch copy (500 repeats: 63 ms; 1000 repeats: 272 ms). That guard does not help fields that have arguments. For those, either compare lengths and then values by name as before, or cache the string for each `FieldNode` so that each field is printed once rather than once per pair. I did not measure either of those two options.

## Behaviour differences checked and not rated as findings

- **Duplicate argument names:** `{ f(x: 1, x: 2) f(x: 1, x: 2) }` was reported by this rule at base and is not at head. Such a document is invalid anyway and `UniqueArgumentNamesRule` is there to reject it.
- **Very long numeric suffixes:** `{ g(a9007199254740992: 1, a9007199254740993: 2) g(a9007199254740993: 2, a9007199254740992: 1) }` passed at base and is reported as conflicting at head. `naturalCompare` loses integer precision, ties the two names, and the sort keeps source order. It needs a schema with argument names like these, which I consider contrived.
- **Ordinary cases:** reordered arguments (`f(x: 1, y: 2)` and `f(y: 2, x: 1)`) are still accepted, and `f(x: 1)` against `f` is still rejected.

## Verification notes

- The existing `OverlappingFieldsCanBeMergedRule-test.ts` passed at head (46 tests).
- My first timing run hit its 300 s `timeout` partway through, and the test run was chained after it in the same command. That command as a whole therefore probably ran a little past the five-minute per-command limit. I reran the unfinished behaviour checks separately at smaller sizes.
- I did not run a type check or lint.
- The clone's `git status` was clean afterwards. The scratch probes are in `clone-work/scratch/`.
