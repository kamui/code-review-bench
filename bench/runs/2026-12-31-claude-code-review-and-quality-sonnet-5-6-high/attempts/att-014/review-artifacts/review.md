## Review: OverlappingFieldsCanBeMergedRule: simplify argument comparison (graphql/graphql-js#3457)

**Verdict: Request changes.** The new comparison is correct on the inputs I checked, but it makes a quadratic validation path 3 to 40 times slower in my measurements.

**Reviewed ref:** `review-head` = `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`, against merge-base `730d5af8e933235fd5aa312a00be465db0b8acf5`. `git status` was clean and `HEAD` matched the PR head before testing.

### Findings

<!-- finding:1 -->
**`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` (helper at 637-650): this change makes pairwise argument comparison much slower.**

`findConflict` runs once for every pair of fields that share a response name, so 1000 repeated fields mean about 500,000 calls. Each call now runs `stringifyArguments` twice. Each run builds a synthetic `ObjectValue`, copies and sorts it, and calls `print` on the whole thing.

The old code returned early when the argument counts differed. With no arguments, which is the common case, it printed nothing at all.

Time to validate `{ <field> × 1000 }` with only this rule, base and head compiled the same way:

| Field | Base | Head | Slowdown |
|---|---|---|---|
| `name` | 71 ms | 2826 ms | about 40× |
| `f(a: 1)` | 3821 ms | 12010 ms | about 3.1× |
| `f(a: 1, b: 2)` | 7962 ms | 21850 ms | about 2.7× |

A query of a few kilobytes can therefore hold a server's thread for seconds. The quadratic pairing already exists in base, and base is already slow when fields have arguments. This change multiplies that cost and adds it to argument-less fields.

**Suggested fix:** compute each node's argument string once and reuse it. Keep the cache scoped to one validation run, for example alongside `cachedFieldsAndFragmentNames`, so a mutated AST can't return a stale string.

I tested a simpler version with a module-level `WeakMap`. For 1000 fields it took 73 ms with no arguments (base 80 ms in that run) and 110 ms with two arguments (base 7633 ms). It gave the same results as head on the nine behaviour cases I compared.

Skipping the call when both argument lists are empty is not enough on its own. It fixes the `name` row, but `f(a: 1, b: 2)` still took 20475 ms. Restoring `sameArguments` is the other option.

<!-- finding:2 -->
**FYI: `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:637`: results change for documents with duplicate argument names.**

- `{ f(a: 1, a: 2) f(a: 1, a: 2) }` reported a conflict in base and reports none on head.
- `{ f(a: 1, a: 1) f(a: 1, b: 2) }` reported none in base and reports a conflict on head.

Head's answers are the more consistent ones, and `UniqueArgumentNamesRule` rejects these documents anyway. No action needed, but "simplify" in the commit title doesn't suggest any behaviour change.

### The five axes

- **Correctness:** No bug found for valid documents. Argument order, input-object field order, string versus block string, differing variables and a missing argument list behaved the same in base and head.
- **Readability:** The single helper is shorter and reuses `sortValueNode`'s object-field sorting. It is reasonably clear.
- **Architecture:** It stays local to the rule and adds no new dependency. The `FIXME` for issue 2203 moved with the code.
- **Security:** The only concern is the CPU cost on client-supplied queries in finding 1.
- **Performance:** See finding 1.

### Verification

- **Tests run:** `OverlappingFieldsCanBeMergedRule-test.ts` and `sortValueNode-test.ts`, 48 passing. The change adds no tests. Existing tests cover differing arguments and reordered arguments.
- **Comparison method:** Scratch Mocha specs in the work directory, on Node v24.21.0. The base rule was extracted with `git show` and compiled with `tsc`. The head figures in the table use the head rule compiled the same way. Shared modules such as `print` and `sortValueNode` went through the repository's test loader in both.
- **Timing precision:** The table shows one timed run per cell after a warm-up. An earlier run, with mixed compilers and a median of three, showed the same pattern. Absolute times will differ in a published build.
- **Condition-inversion experiment:** Not performed. The task does not explicitly permit mutating and testing a disposable copy, so I have not shown by experiment that the tests would catch an inverted comparison.
- **Not run:** The full test suite, type check, lint and build. The execution allowance covers focused tests only.
- **Clone state:** Unchanged; `git status` was still clean and `HEAD` the same after the runs.
