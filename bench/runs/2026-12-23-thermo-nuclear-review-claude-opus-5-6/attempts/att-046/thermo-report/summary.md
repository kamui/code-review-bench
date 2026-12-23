# Thermo Nuclear Review: graphql/graphql-js#3457

Range reviewed: `730d5af8e933235fd5aa312a00be465db0b8acf5..efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`

There is one actionable finding, a performance regression that worsens denial-of-service exposure. For fields with unique argument names, I found no practical change in which queries are accepted or rejected.

## Findings

### [High] Every compared field pair now runs two full AST prints, so a 4 KB query can block validation for about 30 seconds

**Location:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 590-597 (call site) and 637-650 (`stringifyArguments`).

**What changed.** `sameArguments` returned `false` at once when the argument counts differed. When neither field had arguments, `[].every(...)` returned `true` without printing anything. The new code calls `stringifyArguments` on both nodes for every pair. Each call builds a synthetic `ObjectValueNode`, copies and sorts it, and runs `print()`, even when there are no arguments. `print()` calls `visit()`, which builds an enter/leave map over every `Kind` before it visits a node (`src/language/visitor.ts`), so printing an empty object is not cheap.

**Why it multiplies.** `collectConflictsWithin` calls `findConflict` for every pair of fields sharing a response name, and `collectConflictsBetween` does the same across fragments and sub-selections. A field repeated n times is therefore stringified about n² times, with no caching per node. These queries are valid and report no errors, so the `maxErrors` limit never stops the work.

**Evidence.** I timed `validate()` on the base and head revisions with the same script and only this rule enabled, except where noted:

| Query | Size | Base | Head |
| --- | --- | --- | --- |
| `a` repeated 500 times | 1.0 KB | 66 ms | 1,696 ms |
| `a` repeated 1,000 times | 2.0 KB | 204 ms | 6,874 ms |
| `a` repeated 2,000 times | 4.0 KB | 927 ms | 30,114 ms |
| `a` repeated 1,000 times, all default rules | 2.0 KB | 481 ms | 7,180 ms |
| `a(x:1)` and `a` alternating, 500 fields | 2.3 KB | 564 ms | 5,560 ms |
| `a(x:1,y:2)` repeated 500 times | 5.5 KB | 6,753 ms | 12,393 ms |

These are single runs on a shared machine, so the ratios matter more than the exact times. The rule was already quadratic, and slow for fields with arguments, before this change. The change makes that worse and extends it to fields without arguments, which used to be cheap.

**Impact.** The rule is in `specifiedRules`, and `graphql()` calls `validate()` synchronously before execution. A server that accepts arbitrary queries can have its event loop blocked for about 30 seconds by one valid 4 KB request, with no resolver running. Ordinary queries that select the same argument-free field through many fragments also pay the extra cost on each comparison.

**Suggested fix.** Restore the cheap exits before stringifying: report a conflict when the argument counts differ, and treat two empty lists as equal. Caching the string per `FieldNode` would also remove the repeated printing for fields that do have arguments. I have not tested either fix.

## What I checked without finding an actionable problem

- **Same results for unique argument names.** Base and head agreed on all 20,000 generated field pairs, covering reordered, missing and changed arguments, nested lists and objects, strings, block strings, variables and nulls.
- **Duplicate argument names give different results.** `a(x:1,x:2)` compared with itself conflicted on base and does not on head. `a(x:1,x:1)` against `a(x:1,y:2)` passed on base and conflicts on head. Head is more accurate in both cases, and `UniqueArgumentNamesRule` rejects these queries under the default rules anyway.
- **Very long numeric suffixes can falsely conflict.** `naturalCompare` treats `a9007199254740992` and `a9007199254740993` as equal because the numbers exceed safe integer precision. Reordering two such arguments now reports a conflict, which I reproduced. I left it out of the findings because it needs argument names that differ only in numbers above 2^53.
- **API, developer setup and feature gates.** The change touches private helpers in one file. It alters no exports, error messages, dependencies, scripts, configuration or feature gates.

## Tests

The existing suites under `src/validation` and `src/utilities/__tests__` pass on head (362 tests). None of them would catch this slowdown. They run through Babel, which does not type-check. I did not run `tsc` or ESLint because the execution allowance covers only Mocha tests; reading the new node literals against `src/language/ast.ts` showed no type mismatch.
