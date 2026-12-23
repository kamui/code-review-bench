# Thermo Nuclear Review: graphql/graphql-js#3457

Range reviewed: `730d5af8..efdbbcfa` (one file, `OverlappingFieldsCanBeMergedRule.ts`).

There is one actionable finding. The refactor keeps the accept/reject result the same for realistic queries, but it removes the cheap path for fields without arguments, inside a loop that is quadratic in the number of repeated fields.

## 1. Validation time for repeated fields without arguments grows 30-45x, letting a 2 KB query block the server for seconds

**Priority: High** (performance regression, usable for denial of service)

**Location:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 590-591 (the call in `findConflict`) and 637-650 (`stringifyArguments`).

`findConflict` runs once for every pair of fields that share a response name. `collectConflictsWithin` and `collectConflictsBetween` call it from nested loops, so n repeated fields cost about n²/2 calls. The removed `sameArguments` was cheap in the common case: it compared `arguments.length` first, and for two fields without arguments `[].every(...)` returned `true` without printing anything. The new code has no such shortcut. Every pair now builds two synthetic `ObjectValue` nodes, sorts them, and runs the full `print()` visitor twice, even when neither field has arguments. Nothing is cached, so the same field is printed again for every partner it is compared with. Fields that do have arguments are also slower, because the visitor now walks the wrapper object, field and name nodes as well as the values.

I measured `validate()` with the default rules on both revisions, using the same schema and machine. All of these queries are valid and report 0 errors:

| Query | Base | Head |
| --- | --- | --- |
| `{a a a ...}`, 2 KB (1000 fields) | 0.15-0.24 s | 6.6-9.6 s |
| `{hello hello ...}`, 12 KB (2000 fields) | 1.0-1.1 s | 36.5-37.9 s |
| `{a(b:1) a(b:1) ...}`, 2 KB | 0.66-0.76 s | 2.5 s |

**Impact:** validation is synchronous and happens before execution, so a client that can submit arbitrary queries can block a Node.js server's event loop for several seconds with a 2 KB request, and for over half a minute with 12 KB. The `maxErrors` limit does not help because the query produces no errors, and the parser at this revision has no token limit. The quadratic loop, and a slower path for fields with arguments, already existed on base. This change makes the worst 2 KB query I measured roughly 10 times more expensive (0.76 s to 6.6-9.6 s), and extends the cost to argument-less fields, which any schema has. Existing tests pass because none of them exercises this scale.

**Suggested fix:** before stringifying, treat two empty argument lists as equal and lists of different length as conflicting. To also recover the cost for fields with arguments, compute each field node's string once and reuse it, for example in a `Map` keyed by `FieldNode` for the lifetime of the rule instance.

## What else was checked

- **Same results on ordinary queries.** I compared base and head on 20,000 generated pairs of fields with unique argument names, covering reordered arguments, nested objects and lists, strings, block strings, variables, nulls and enums. There were no differences.
- **Duplicate argument names, not reported.** `{a(b:1,b:2) a(b:1,b:2)}` no longer gets a "differing arguments" error from this rule. The document is still rejected by the unique-argument-names rule under the default rules, and the new result is arguably more accurate.
- **Very large numeric suffixes, not reported.** Argument names that differ only in a number above 2^53, such as `a9007199254740992` and `a9007199254740993`, tie in `naturalCompare`. Reordering them now produces a false conflict. I reproduced this, but no realistic schema has such names.
- **Security and compatibility.** Apart from the finding above, there are no changes to public exports, error text, configuration, build steps or feature gates.
- **Tests and tooling.** The full unit test suite (1860 tests), `tsc --noEmit`, and ESLint and Prettier on the changed file all pass on head.
