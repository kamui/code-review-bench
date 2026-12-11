# Thermo Nuclear Review: `graphql/graphql-js#3457`

- **Commit reviewed**: `730d5af8e933235fd5aa312a00be465db0b8acf5..efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`
- **Changed file**: `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`

## Findings

### Finding 1: Severe Validation Performance Regression and CPU Denial-of-Service Amplification via Unconditional `stringifyArguments`

- **Priority**: High
- **File**: `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts` (lines 591–650; call site at line 591 and implementation at lines 637–650)
- **Evidence traced**:
  - Previously, `findConflict` called `sameArguments(args1, args2)`, which immediately returned `false` in $O(1)$ when `arguments1.length !== arguments2.length`, returned `true` in $O(1)$ with zero allocations when both fields had zero arguments (`[].every(...)`), returned `false` without printing any values when an argument name was missing in `arguments2`, and short-circuited on the first differing argument value.
  - This PR replaces `sameArguments` with `stringifyArguments(node1) !== stringifyArguments(node2)` (line 591), where `stringifyArguments` (lines 637–650) unconditionally maps `fieldNode.arguments ?? []` into a synthetic `ObjectValueNode` and calls `print(sortValueNode(inputObjectWithArgs))` on both `node1` and `node2` with no empty-argument fast path, no argument-count check, and no per-`FieldNode` memoization.
  - Tracing `print()` (`src/language/printer.ts:13-15`) into `visit()` (`src/language/visitor.ts:184-187, 226-229`) shows that **every single call** to `print()` iterates all 44 values of `Object.values(Kind)` to allocate and populate a new `Map` via 44 `getEnterLeaveForKind()` calls, and runs the full AST reducer traversal (cloning edited nodes via `Object.defineProperties({}, Object.getOwnPropertyDescriptors(node))`).
  - `findConflict` is called for all $\binom{N}{2} = N(N-1)/2$ pairs of overlapping fields with the same response name in `collectConflictsWithin` (lines 483–505) and for every Cartesian-product pair in `collectConflictsBetween` (lines 513–548). Consequently, every overlapping field pair—including the overwhelmingly common case of fields with **zero arguments**—now executes `sortValueNode()` and `print()` twice per pair.
  - Benchmark measurements comparing `main` (`730d5af8`) vs `review-head` (`efdbbcfa`) through full `validate(schema, doc)` with `specifiedRules`:
    - Valid query with 500 repeated zero-argument fields (`{ a a ... }`, 1,003 bytes, 124,750 pairs, 0 errors): `main` = 43.4 ms, `review-head` = 1,350.5 ms (**31.1x slower**).
    - Valid query with 1,000 repeated zero-argument fields (`{ a a ... }`, 2,003 bytes, 499,500 pairs, 0 errors): `main` = 189.7 ms, `review-head` = 6,347.8 ms (**33.5x slower**).
    - Invalid query with 1 field carrying a ~14 KB input-object argument vs 99 zero-argument fields (14,223 bytes, 99 errors, staying below `validate()`'s default `maxErrors = 100` limit in `src/validation/validate.ts:31-33, 47, 60-68`): `main` = 73.0 ms, `review-head` = 2,882.9 ms (**39.5x slower**), because the O(1) length check was removed and the large argument AST is re-copied, re-sorted, and re-printed 99 times.
    - Benign fragment-heavy query (40 fragments each selecting `node { id name child { id name } }`, 2,703 bytes, 0 errors): `main` = 22.6 ms, `review-head` = 73.5 ms (**3.2x slower**).
    - Repeated 2-argument fields (`N = 50`, 1,303 bytes, 0 errors): `main` = 41.6 ms, `review-head` = 106.8 ms (**2.6x slower**).
- **Failure / Vulnerability**:
  - **CPU Denial-of-Service amplification**: GraphQL servers run `validate()` synchronously on untrusted client queries in the single-threaded Node.js event loop. Because repeated identical zero-argument fields produce **0 validation errors**, `validate()`'s built-in `maxErrors = 100` DoS safeguard (`src/validation/validate.ts:31-33, 60-68`) never aborts execution. A 2 KB spec-valid query blocks the event loop for ~6.3 seconds (33.5x worse than `main`), and because pair count grows quadratically ($O(N^2)$), a 4 KB query blocks for ~25 seconds. Similarly, an attacker staying under `maxErrors = 100` can trigger ~40x CPU amplification by pairing one large argument against 99 zero-argument fields.
  - **General validation latency regression**: Even legitimate, moderate fragment-composed queries with overlapping zero-argument fields (e.g., Relay/Apollo queries) incur a >3x full-validation slowdown.
  - **Remediation direction**: Preserve the `args1.length !== args2.length` and empty-argument (`args1.length === 0`) fast paths before stringification, and/or memoize stringified arguments per `FieldNode` within `OverlappingFieldsCanBeMergedRule` (alongside `cachedFieldsAndFragmentNames` on line 69).

### Finding 2: False Validation Conflict on Valid Reordered Field Arguments with Colliding 16+ Digit Numeric Names

- **Priority**: Low
- **File**: `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts` (lines 637–650)
- **Evidence traced**:
  - Previously, `sameArguments` compared top-level field argument names by exact string equality (`argument.name.value === argument1.name.value`), so any two field selections with the same arguments in different orders always matched regardless of argument names.
  - In `stringifyArguments` (lines 641–649), top-level `ArgumentNode`s are converted into `ObjectFieldNode`s and sorted via `sortValueNode(inputObjectWithArgs)`. `sortValueNode` (`src/utilities/sortValueNode.ts:44-46`) sorts field names using `naturalCompare(fieldA.name.value, fieldB.name.value)`.
  - In `src/jsutils/naturalCompare.ts` (lines 16–37, 50), consecutive digit runs are accumulated into an IEEE-754 double (`aNum = aNum * 10 + aChar - DIGIT_0`). Any two distinct equal-length argument names whose digit runs exceed `Number.MAX_SAFE_INTEGER` (16+ digits) and round to the same floating-point value (or `Infinity` at 309+ digits) compare equal (`naturalCompare('a9007199254740992', 'a9007199254740993') === 0`).
  - Because `Array.prototype.sort` is stable, `sortValueNode` preserves the original input order of those argument names.
  - Reproduced directly against `main` vs `review-head` on schema `type Query { f(a9007199254740992: Int, a9007199254740993: Int): String }` and valid query `{ f(a9007199254740992: 1, a9007199254740993: 2) f(a9007199254740993: 2, a9007199254740992: 1) }`:
    - `main`: `[]` (valid).
    - `review-head`: `['Fields "f" conflict because they have differing arguments. Use different aliases on the fields to fetch both if this was intentional.']` (false conflict, because `stringifyArguments` produces `"{a9007199254740992: 1, a9007199254740993: 2}"` vs `"{a9007199254740993: 2, a9007199254740992: 1}"`).
- **Failure / Vulnerability**:
  - **Correctness regression on spec-valid queries**: GraphQL `Name` tokens permit arbitrary-length digit suffixes, and the GraphQL specification states that field arguments are unordered. This change causes `OverlappingFieldsCanBeMergedRule` to falsely reject valid overlapping field selections when reordered argument names contain colliding 16+ digit numeric runs. (While nested input object fields already went through `sortValueNode` prior to this PR, top-level field arguments did not and previously succeeded.)
