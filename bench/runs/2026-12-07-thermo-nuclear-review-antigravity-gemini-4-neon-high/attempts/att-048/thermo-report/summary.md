# Thermo Nuclear Review: `graphql/graphql-js#3457`

- **Commit range:** `730d5af8e933235fd5aa312a00be465db0b8acf5..efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`
- **Modified file:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`

## Actionable Findings

### Finding 1: Severe CPU Performance Regression and Validation DoS Amplification via Unconditional `stringifyArguments()` on Every Overlapping Field Pair

- **Priority:** High
- **Location:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591-650` (specifically the call at line 591 and `stringifyArguments` at lines 637–650)
- **Failure / Vulnerability:**
  Replacing `sameArguments(args1, args2)` with `stringifyArguments(node1) !== stringifyArguments(node2)` removes all O(1) short-circuit paths (empty arguments, differing argument counts, missing argument names, and early mismatch on argument values) and forces two full AST copy + sort + `print()`/`visit()` traversals for **every** non-mutually-exclusive overlapping field pair — including fields with **zero arguments**. This causes a severe performance regression on normal component-composed GraphQL queries (4x–8x slower) and amplifies algorithmic CPU Denial-of-Service on small valid or invalid GraphQL queries by **30x–450x**, allowing tiny (~2–5 KB) queries to freeze a GraphQL server's single-threaded Node.js event loop for multiple seconds even when `validate()`'s default `maxErrors: 100` DoS guard is enabled.
- **Traced Evidence:**
  1. **Before this PR (`sameArguments`):**
     - When two overlapping fields had **no arguments** (`[]` vs `[]`, the overwhelmingly common case for fields like `id`, `__typename`, `name`), `arguments1.length !== arguments2.length` was `false` and `arguments1.every(...)` returned `true` immediately with zero allocations and zero calls to `sortValueNode()` or `print()`.
     - When two overlapping fields had **differing argument counts**, `if (arguments1.length !== arguments2.length) return false;` short-circuited in O(1) without touching any argument values.
     - When two overlapping fields had **differing argument names** or **differing values on an earlier argument**, `sameArguments` exited on the first mismatch (`if (!argument2) return false;` or `every(...)` short-circuit) without sorting or printing remaining arguments.
  2. **After this PR (`stringifyArguments` at lines 591 and 637–650):**
     - `findConflict()` unconditionally executes `stringifyArguments(node1) !== stringifyArguments(node2)` on every non-mutually-exclusive pair of overlapping fields, without any `args.length === 0` fast path, `args1.length !== args2.length` check, or per-`FieldNode` memoization.
     - Every call to `stringifyArguments()` allocates a new mapped array, constructs a synthetic `ObjectValueNode`, calls `sortValueNode()` (`src/utilities/sortValueNode.ts:13-47`, which copies the object and maps/sorts its fields), and calls `print()` (`src/language/printer.ts:13-15`).
     - `print()` delegates to `visit(ast, printDocASTReducer)` (`src/language/visitor.ts:179-187`), which on **every single invocation** allocates a fresh `Map` (`enterLeaveMap`) and iterates over all 45 entries of `Object.values(Kind)` to populate it before traversing the AST.
     - Because `collectConflictsWithin()` (`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:487-504`) runs in O(N²) over overlapping fields in a selection set and `collectConflictsBetween()` (lines 527–547) runs in O(N × M) across fragments and sub-selection sets, `stringifyArguments()` is invoked O(N²) times even for identical no-arg fields.
     - Furthermore, `OverlappingFieldsCanBeMergedRule`'s `SelectionSet` visitor (lines 72–89) computes all conflicts via `findConflictsWithinSelectionSet(...)` into an in-memory `conflicts` array **before** iterating over `conflicts` and calling `context.reportError(...)`. Consequently, `validate()`'s `maxErrors` DoS protection (`src/validation/validate.ts:31-33, 59-70`) cannot abort execution while `findConflictsWithinSelectionSet` is spending seconds inside `stringifyArguments()` — and for valid queries with 0 errors, `maxErrors` never triggers at all.
  3. **Measured Benchmarks (`main` vs `review-head`, identically transpiled via `tsc`, run against the clone):**
     - **Valid repeated no-arg field `{ a a ... }` (0 errors):**
       - N=100 (203 bytes, 4,950 pairs): `6.76ms` -> `60.78ms` (**9.0x slower**)
       - N=300 (603 bytes, 44,850 pairs): `14.77ms` -> `478.65ms` (**32.4x slower**)
       - N=500 (1,003 bytes, 124,750 pairs): `35.64ms` -> `1,307.31ms` (**36.7x slower**)
       - N=1,000 (2,003 bytes, 499,500 pairs): `128.66ms` -> `5,575.08ms` (**43.3x slower** in rule; `166.51ms` -> `5,480.48ms` in full `validate()`)
     - **Realistic component-composed query (50 fragments × 6 overlapping no-arg fields `id`, `name`, `email`, `avatar`, `role`, `createdAt`):**
       - Full `validate()` (all `specifiedRules`): `23.22ms` -> `99.09ms` (**4.3x slower**)
       - `OverlappingFieldsCanBeMergedRule` alone: `11.64ms` -> `90.85ms` (**7.8x slower**)
     - **Differing argument counts (1 field with a 50-element input-object list arg + 200 no-arg fields, 5.1 KB query):**
       - `7.19ms` -> `2,116.89ms` (**294.5x slower**)
     - **Differing argument names (51 fragments each selecting `a(y_i: [...])` with distinct argument names and a 10-element input-object list):**
       - Rule alone: `5.98ms` -> `2,694.01ms` (**450.6x slower**)
       - Full `validate()` with default `maxErrors: 100`: `15.88ms` -> `3,237.89ms` (**203.9x slower**; aborts at 101 errors only *after* all 3.2 seconds of `stringifyArguments()` work have completed)

### Finding 2: False-Positive Validation Failure on Spec-Valid Reordered Field Arguments Whose Names Collide Under `naturalCompare()`

- **Priority:** Low
- **Location:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:637-650` (and comparison at line 591)
- **Failure / Vulnerability:**
  Because `stringifyArguments()` now relies on `sortValueNode()` to canonically order field arguments by name instead of matching argument names by exact string equality (`argument.name.value === argument1.name.value`), it inherits `naturalCompare()`'s IEEE-754 floating-point precision loss for numeric substrings exceeding `Number.MAX_SAFE_INTEGER` (16+ digits). When a field defines two arguments whose names have equal length and differ only in digits beyond safe-integer precision (for example, `a9007199254740992` and `a9007199254740993`), `naturalCompare()` returns `0`, stable `Array.prototype.sort()` preserves each call's input order, and `OverlappingFieldsCanBeMergedRule` falsely rejects a spec-valid query that passed validation before this PR.
- **Traced Evidence:**
  1. In `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:641-649`, `stringifyArguments()` maps `fieldNode.arguments` into `ObjectFieldNode`s and calls `print(sortValueNode(inputObjectWithArgs))`.
  2. `sortValueNode()` (`src/utilities/sortValueNode.ts:36-47`) sorts `fields` via `.sort((fieldA, fieldB) => naturalCompare(fieldA.name.value, fieldB.name.value))`.
  3. `naturalCompare()` (`src/jsutils/naturalCompare.ts:16-38, 50`) parses consecutive ASCII digits into standard JavaScript `number`s (`aNum = aNum * 10 + aChar - DIGIT_0`) and, when the loop ends without finding a difference, returns `aStr.length - bStr.length`.
  4. For valid GraphQL argument names `"a9007199254740992"` and `"a9007199254740993"`, both numeric suffixes evaluate to `9007199254740992` in IEEE-754 double precision and both strings have length 17, so `naturalCompare("a9007199254740992", "a9007199254740993") === 0`.
  5. Verified end-to-end with `validate()` on:
     ```graphql
     {
       someField(a9007199254740992: 1, a9007199254740993: 2)
       someField(a9007199254740993: 2, a9007199254740992: 1)
     }
     ```
     - **`main` (base):** `[]` (valid — `sameArguments` matches argument names via `===`).
     - **`review-head`:** falsely returns `GraphQLError`: `'Fields "someField" conflict because they have differing arguments. Use different aliases on the fields to fetch both if this was intentional.'` because `stringifyArguments` produces `"{a9007199254740992: 1, a9007199254740993: 2}"` vs `"{a9007199254740993: 2, a9007199254740992: 1}"`.

## Non-Issues Verified

- **Type checking and existing unit tests:** `tsc --noEmit` exits cleanly with 0 errors and all 46 tests in `src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts` pass.
- **Duplicate argument names:** Unlike the previous asymmetric `sameArguments()` (which missed cases such as `f(a: 1, a: 1)` vs `f(a: 1, b: 1)` or `f(a: 1, a: 2)`), `stringifyArguments()` symmetrically flags differing duplicate argument lists.
- **Devex and feature gates:** No build/test scripts, environment variables, public exports, or feature gates are modified.
