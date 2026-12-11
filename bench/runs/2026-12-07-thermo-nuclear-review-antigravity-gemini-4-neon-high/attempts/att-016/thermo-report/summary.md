# Thermo Nuclear Review: `graphql/graphql-js#3457`

- **Range reviewed**: `730d5af8e933235fd5aa312a00be465db0b8acf5..efdbbcfacd92adb78e002f2b8a61f2a6a1504c19` (`main...review-head`)
- **Changed file**: `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`

## Findings

### 1. Severe performance and CPU-exhaustion DoS regression in `stringifyArguments`

- **Priority**: High
- **Location**: `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 590-597 and 637-650
- **Summary & Evidence**:
  Replacing `sameArguments(args1, args2)` with `stringifyArguments(node1) !== stringifyArguments(node2)` removes all fast-path short-circuits and runs full AST synthesis, recursive sorting, and `print()`/`visit()` traversal on **both** `FieldNode`s on every pairwise overlapping-field comparison—without memoization:

  1. **No fast path for argument-less fields (the common case)**: Previously, when neither field had arguments (`args1.length === 0 && args2.length === 0`), `sameArguments` returned `true` immediately from `arguments1.every(...)` with zero allocations. Now `stringifyArguments` allocates `args.map(...)`, wraps it in a synthetic `ObjectValueNode`, runs `sortValueNode` (`src/utilities/sortValueNode.ts:13-47`), and invokes `print(...)` (`src/language/printer.ts:13-15`).
  2. **No O(1) length or name-mismatch short-circuit**: Previously, `sameArguments` returned `false` in O(1) when `arguments1.length !== arguments2.length`, and exited on the first missing argument name (`if (!argument2) return false`) or first differing argument value without touching remaining arguments. Now `stringifyArguments` recursively clones, sorts, and prints all arguments of both fields before comparing strings.
  3. **Amplified per-call overhead in `visit()`**: Every call to `print()` calls `visit(ast, printDocASTReducer)` (`src/language/visitor.ts:179-307`), which allocates a new `Map` and loops over all `Object.values(Kind)` entries via `getEnterLeaveForKind` (`src/language/visitor.ts:184-187`). Additionally, wrapping arguments in synthetic `ObjectValueNode` + `ObjectFieldNode` containers causes `visit()` to treat those containers as edited on leave and clone each via `Object.defineProperties({}, Object.getOwnPropertyDescriptors(node))` (`src/language/visitor.ts:226-233`), making even matching scalar-argument comparisons ~2–3x slower than before.
  4. **Quadratic amplification & bypass of `maxErrors` DoS guard**: `findConflict` is called for every pair of overlapping fields with the same response name in `collectConflictsWithin` ($O(n^2)$ pairs, lines 488-503) and `collectConflictsBetween` ($O(n \cdot m)$ pairs, lines 530-545), and `stringifyArguments` is never cached per `FieldNode`. Because `OverlappingFieldsCanBeMergedRule` is in `specifiedRules`, this runs synchronously on every incoming GraphQL query during `validate()`. Crucially, `validate()`'s `maxErrors = 100` DoS guard (`src/validation/validate.ts:31-33, 60-68`) does not mitigate this:
     - Valid queries with repeated argument-less fields (e.g. `{ a a ... }` or overlapping fragments) emit **0 errors**, so `maxErrors` never triggers.
     - Invalid queries with conflicting arguments finish the entire `findConflictsWithinSelectionSet` traversal before reporting any error to `context.reportError` (lines 73-88).

  **Measured impact (`main` vs `review-head`, warmed up)**:
  - Realistic valid query (30 fragments each selecting `{ id name }`, zero arguments, full `validate()` with `specifiedRules`): **9.56 ms -> 24.30 ms (2.5x slower)**.
  - Valid 1 KB query with 500 repeated argument-less fields (`{ a a ... }`, 0 errors): **59.88 ms -> 1,567.58 ms (26.2x slower)** under full `validate()`, and **50.66 ms -> 1,538.39 ms (30.4x slower)** under `OverlappingFieldsCanBeMergedRule` alone.
  - Valid 2 KB query with 1,000 repeated argument-less fields (`{ a a ... }`, 0 errors, isolated rule): **174.87 ms -> 6,072.90 ms (34.7x slower; >6 seconds of synchronous event-loop blocking from a 2 KB query)**.
  - Differing argument counts (`500x a` + `10x a(x: [200 ints])`, ~4.5 KB query, isolated rule): **111.39 ms -> 6,164.22 ms (55.3x slower)**; (`200x a` + `10x a(x: [200 ints])`, full `validate()`): **101.64 ms -> 1,915.66 ms (18.8x slower)**.
  - Matching 2-argument fields (`100x a(x: [1], y: [2])`, isolated rule): **314.62 ms -> 576.69 ms (1.8x slower)**; microbenchmark of 10,000 pairs: no-args **1.15 ms -> 121.03 ms (>100x slower)**, 0-vs-2-args **0.74 ms -> 536.51 ms (>700x slower)**, same 2 scalar args **323.20 ms -> 982.86 ms (3.0x slower)**.

- **Failure / Vulnerability**:
  Introduces a severe algorithmic CPU-exhaustion DoS amplification on GraphQL servers validating untrusted queries—allowing tiny valid queries (~2 KB) with no arguments at all to block the Node.js event loop for multiple seconds without triggering `maxErrors`—and causes a measurable latency regression (~2.5x on full validation) on legitimate multi-fragment queries with overlapping argument-less fields.

- **Suggested Remediation**:
  Short-circuit empty and mismatched-length argument lists (e.g., return early if both `args1.length === 0 && args2.length === 0` or `args1.length !== args2.length`), and/or memoize `stringifyArguments(fieldNode)` in a `Map<FieldNode, string>` scoped to the `OverlappingFieldsCanBeMergedRule` visitor (alongside `cachedFieldsAndFragmentNames`).

### 2. False-positive validation conflicts for distinct argument names that collide under `naturalCompare`

- **Priority**: Low
- **Location**: `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 591 and 637-650
- **Summary & Evidence**:
  Previously (`main`), `sameArguments` matched top-level field arguments by exact string equality (`argument.name.value === argument1.name.value`), so argument ordering was independent of `naturalCompare`. In `review-head`, `stringifyArguments` wraps top-level field arguments in an `ObjectValueNode` and passes it to `sortValueNode` (`src/utilities/sortValueNode.ts:13-47`), which sorts fields using `naturalCompare(fieldA.name.value, fieldB.name.value)` (`src/utilities/sortValueNode.ts:44-46`).

  In `src/jsutils/naturalCompare.ts:16-37`, contiguous ASCII digit sequences are parsed into IEEE-754 JavaScript `number`s (`aNum = aNum * 10 + aChar - DIGIT_0`). Above `Number.MAX_SAFE_INTEGER` (`9007199254740991`), distinct integer runs round to the same `number`, so distinct equal-length GraphQL argument names such as `a9007199254740992` and `a9007199254740993` compare equal (`naturalCompare("a9007199254740992", "a9007199254740993") === 0`). Because `Array.prototype.sort` is stable, `sortValueNode` preserves each field's input argument order instead of producing a canonical order.

  **Verified reproduction (`main` vs `review-head`)**:
  For the valid GraphQL query (with schema `type Query { f(a9007199254740992: Int, a9007199254740993: Int): String }`):
  ```graphql
  {
    f(a9007199254740992: 1, a9007199254740993: 2)
    f(a9007199254740993: 2, a9007199254740992: 1)
  }
  ```
  - On `main`: `validate()` returns `[]` (valid, per GraphQL spec: arguments are unordered).
  - On `review-head`: `stringifyArguments` returns `"{a9007199254740992: 1, a9007199254740993: 2}"` vs `"{a9007199254740993: 2, a9007199254740992: 1}"`, and `validate()` falsely reports: `Fields "f" conflict because they have differing arguments. Use different aliases on the fields to fetch both if this was intentional.`

- **Failure / Vulnerability**:
  Breaks GraphQL spec compliance ("Arguments are unordered") and regresses existing behavior from `main` by falsely rejecting valid queries whose overlapping fields have distinct equal-length argument names containing numeric runs > `Number.MAX_SAFE_INTEGER` that round to the same float64 value when passed in different orders.

- **Suggested Remediation**:
  Use a strict total order (e.g., lexicographical code-unit comparison as a tie-breaker when `naturalCompare` returns `0`, or direct lexicographical comparison since canonical equality comparison does not require human-friendly natural sorting) when canonicalizing field/argument names for equality comparison.
