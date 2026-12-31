## Review: graphql/graphql-js#3457, OverlappingFieldsCanBeMergedRule: simplify argument comparison

**Verdict: Request changes.** The new comparison gives correct results, but it makes validation up to 47x slower on small, valid queries that repeat a field. That needs fixing before merge.

**Reviewed ref:** `review-head` at `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`, against `main` at `730d5af8e933235fd5aa312a00be465db0b8acf5`. The checkout was clean and on this ref before and after testing.

### Findings

**Critical:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` (helper at 637-650): printing both argument lists for every field pair makes validation of small repeated-field queries many times slower, which is a denial-of-service risk (regression).

`findConflict` runs once per pair of fields sharing a response name, so a selection with *n* repeats calls it about n²/2 times. On `main`, `sameArguments` compared lengths first and printed nothing when there were no arguments, or when counts or names differed. Now every call builds two synthetic `ObjectValueNode`s, sorts them and runs two full `print()` visits, even for `{ hello hello }`.

Median of three `validate()` calls with only this rule, base vs. head:

| Query | Size | `main` | `review-head` | Slowdown |
|---|---|---|---|---|
| `hello` × 500 | 3 KB | 19 ms | 683 ms | 35x |
| `hello` × 1000 | 6 KB | 71 ms | 2.7 s | 39x |
| `hello` × 2000 | 12 KB | 289 ms | 13.6 s | 47x |
| `f(a: 1)` × 1000 | 8 KB | 3.8 s | 12.0 s | 3.2x |

With all specified rules enabled, `hello` × 500 still goes from 20 ms to 689 ms. These queries are valid, so `maxErrors` never stops the work. Validation is synchronous, so one unauthenticated 12 KB request can block a server's event loop for over 13 seconds.

The quadratic pair comparison, and the slow case where arguments are present, already exist on `main`. This change makes both worse and removes the cheap path for fields without arguments.

**Fix:** compute the string once per field node and reuse it, for example in a `Map<FieldNode, string>` created per rule invocation alongside `cachedFieldsAndFragmentNames`. A scratch version using a `WeakMap` cache took 20 ms for `hello` × 500 (`main`: 17 ms) and 25 ms for `f(a: 1)` × 500 (`main`: 848 ms), so it keeps this simplification and also improves the existing slow case. Restoring `sameArguments` with its early exits would remove the regression only.

**Optional:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:637-650`: the change also alters results for duplicate argument names, and no test covers it.

For `{ f(a: 1, a: 1) f(a: 1, b: 2) }`, `main` reports no conflict from this rule, because the old one-directional lookup matched both `a` arguments and never checked `b`. `review-head` correctly reports "they have differing arguments". The new result is better, and `UniqueArgumentNamesRule` already rejects such queries, so the impact is small. The commit is titled only as a simplification, though, so a later return to the old lookup would silently undo the fix.

**Fix:** add a case for this query to `OverlappingFieldsCanBeMergedRule-test.ts` and mention the behavior change in the commit body.

### Five axes

- **Correctness:** No wrong results found. Argument order, nested input object order, missing arguments and differing values all behave as on `main`. The only difference seen is the duplicate-argument case above.
- **Readability:** Better. One helper replaces two, and the unordered comparison is easier to follow.
- **Architecture:** Reusing `sortValueNode` fits the codebase. No dead code or unused imports remain from the removed helpers.
- **Security:** See the Critical finding.
- **Performance:** See the Critical finding.

### Verification

- **Tests:** all 521 tests pass in `src/validation/__tests__`, and all 361 pass in `src/utilities/__tests__`. None of them would catch the slowdown.
- **Base vs. head:** I ran both versions of the rule from a scratch script outside the clone, on Node v24.21.0. Absolute times will vary by machine.
- **Not run:** The condition-inversion experiment, because the task does not explicitly permit testing a mutated copy. The type check, lint, build and full test suite were also not run, because the allowance covers focused Mocha tests only.
- **Author's verification:** The packet and commit message do not mention any tests or benchmarks.
