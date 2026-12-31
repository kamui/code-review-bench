## Review: OverlappingFieldsCanBeMergedRule: simplify argument comparison (graphql/graphql-js#3457)

**Verdict: Request changes.** There is one required change: a performance regression in a validation rule that runs on untrusted queries. The simplification itself is sound, and the fix is small.

**Reviewed ref:** `review-head` at `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`, against merge-base `730d5af8e933235fd5aa312a00be465db0b8acf5`. `git status --short` was empty before and after testing.

### Context

The change replaces `sameArguments` and `stringifyValue` with `stringifyArguments`. The new function wraps a field's arguments in a synthetic `ObjectValue`, sorts it with `sortValueNode`, prints it, and compares the two strings. It touches one file (+15/-27) and is presented as a refactor.

### Findings

#### 1. Regression, performance and security

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` — `findConflict` now sorts and prints both fields' arguments for every pair of fields that share a response name, even when neither field has arguments. `collectConflictsWithin` compares all pairs, so N repeated fields cost about N² `print` calls, and each `print` call runs a full `visit()` that rebuilds its enter/leave map. The old `sameArguments` returned without printing when the argument counts differed or were both zero.

Median time for `validate()` with all `specifiedRules`; every query is valid:

| Query | Size | Base | Head |
|---|---|---|---|
| `name` × 100 | 0.5 KB | 2.0 ms | 27.9 ms |
| `name` × 1000 | 5 KB | 68 ms | 2,671 ms |
| `f(a: 1, b: 2)` × 100 | 1.4 KB | 73 ms | 184 ms |
| `f(a: 1, b: 2)` × 500 | 7 KB | 1,802 ms | 4,669 ms |

Validation is synchronous and runs on client-supplied documents, so a 5 KB query with no arguments now blocks a server's event loop for about 2.7 s, roughly 39 times longer than before. The quadratic comparison and the slow case with arguments already exist in the base. This change makes the case with arguments about 2.6 times slower and makes the previously cheap no-argument case expensive.

Suggested fix: keep `stringifyArguments`, but compute it once per field node. For example, use a `Map<FieldNode, string>` created per rule invocation next to `cachedFieldsAndFragmentNames`. I timed a scratch version that memoises by node: the four rows above became 2.5, 89, 7.8 and 56 ms, so it stays close to base without arguments and is much faster than base with them. A smaller alternative is to restore the early exits for differing and zero argument counts, which fixes only the no-argument regression. Please also add a benchmark with many repeated fields, because nothing in `benchmark/` targets this case.

### Five axes

- **Correctness:** No regression found for valid documents. I compared the base and head rules on 14 argument pairs, covering reordering, missing arguments, differing values, variables, nested input objects and strings containing `, b: `. Eleven matched. Two of the differences need duplicate argument names, which `UniqueArgumentNamesRule` already rejects, and head gives the better answer in both. The third needs two argument names that differ only in an integer above 2^53, where `naturalCompare` reports a tie. That is not a practical concern.
- **Readability:** Improved. One helper replaces two, and the FIXME is no longer duplicated at the call site.
- **Architecture:** Good reuse of `sortValueNode`. No dead code or unused imports left behind.
- **Security:** See finding 1. No other concerns.
- **Performance:** See finding 1.

### Verification

- **Unit suite:** the full suite passes on the reviewed ref (1860 passing).
- **Existing tests for this rule:** they cover added, missing, renamed, reordered and differing arguments, plus reordered input object fields. None of them covers cost.
- **Condition inversion experiment:** not performed, because the task does not explicitly permit testing a mutated copy. I therefore have no experimental evidence on whether the tests would catch an inverted comparison.
- **Not run:** `tsc`, ESLint, Prettier and the build, which are outside the execution allowance.
- **Side effect:** the clone contains an untracked, git-ignored `node_modules/.cache/@babel` directory. My first test run may have created it, since it ran with Babel's cache enabled. Tracked files are unchanged.

### Recommendation

- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Finding 1 must be addressed
