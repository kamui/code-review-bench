# Code review: `main...review-head` (`efdbbcfa`)

One commit, one file: `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`. The rule's existing test file passes on the head (46 tests).

## Standards

No hard violations. Two judgement calls.

### S1. Behaviour change for duplicate argument names has no test

- **Where:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` and `:637-650`
- **Type:** judgement call
- **Standard:** `.github/CONTRIBUTING.md`, "Getting Started" step 4: "If you've added code, add tests."

The commit is titled "simplify argument comparison", but its results differ from the old code when a field repeats an argument name. The old code used `find` by name, so it only ever compared against the first match. The new code compares the whole sorted argument list. Number of errors from this rule alone:

| Query | `main` | head |
|---|---|---|
| `{ f(a:1, a:1) f(a:1, b:2) }` | 0 | 1 |
| `{ f(a:1, a:2) f(a:1, a:2) }` | 1 | 0 |
| `{ f(a:1, b:2) f(a:1, a:1) }` | 1 | 1 |

**Why it matters:** The new results look more correct: the old check depended on field order (rows 1 and 3) and reported identical calls as conflicting (row 2). But the change is not mentioned in the commit message and no test covers it, so a later refactor could silently reverse it. Impact is low, because such queries are already invalid under `UniqueArgumentNamesRule`; mainly the set of reported errors changes. This is not a hard violation because the change is a refactor, and existing tests cover added, missing, conflicting and reordered arguments.

**Suggested fix:** Add one or two cases to `src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts`, next to "conflicting arg names" (line 206). For example, `(a:1, a:1)` against `(a:1, b:2)` should conflict, and two identical calls with a repeated argument should not.

### S2. Possible Primitive Obsession (minor, optional)

- **Where:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:641-649`
- **Type:** judgement call (baseline smell)

```ts
const inputObjectWithArgs: ObjectValueNode = {
  kind: Kind.OBJECT,
  fields: args.map((argNode) => ({
    kind: Kind.OBJECT_FIELD,
```

The arguments are wrapped in a made-up `ObjectValueNode` so that `sortValueNode` and `print` can be reused, and equality is then decided by comparing strings.

**Why it matters:** The reason for building an object literal that never existed in the source is not stated, so a reader has to work it out.

**Suggested fix:** A one-line comment is enough, such as "Arguments are unordered, so treat them as an input object to reuse its sorting". Restructuring is not needed: the `print(sortValueNode(...))` approach was already used in this file and is also used in `src/utilities/findBreakingChanges.ts:538`.

## Spec

**Spec used:** the PR/commit title, "OverlappingFieldsCanBeMergedRule: simplify argument comparison". No issue text or PR body was available. The findings read "simplify" as keeping `main`'s results and roughly its cost; the title does not say this outright.

The title is implemented, and nothing it asks for is missing. The change is not a pure simplification, though: it causes one large slowdown and two behaviour differences.

### P1. Fields with no arguments now pay for a full build, sort and print on every comparison

- **Where:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` and `:637-650`
- **Type:** (c) implementation looks wrong
- **Spec:** "simplify argument comparison"

On `main`, two empty argument lists passed the length check and `every` on `[]` returned true, so nothing was printed. Lists of different lengths also exited early. The head builds a synthetic object node, sorts it and runs `print()` (a full `visit`) twice for every pair, even when there are no arguments. The number of pairs grows quadratically with repeated response names, so the cost multiplies. Timings are the best of 5 runs of this rule alone, after parsing:

| Query | `main` | head |
|---|---|---|
| `f` repeated 1000 times, no arguments | 78.6 ms | 2767.1 ms (about 35x) |
| `f(a:1,b:2)` repeated 1000 times | 7116.9 ms | 19448.0 ms (about 2.7x) |
| `f` repeated 30 times, no arguments | 0.3 ms | 2.5 ms |

**Why it matters:** Fields without arguments are the common case. Validation runs on untrusted queries, and here a query of about 2 KB goes from under 0.1 s to nearly 3 s. `main` was already quadratic, and already slow when arguments are present; the change makes both cases worse.

**Suggested fix:** Restore the cheap exits before stringifying: differing if the lengths differ, equal if both are empty. That fixes the no-argument case. For the with-arguments case, compute each field's string once, for example with a `WeakMap` keyed by `FieldNode`.

### P2. Results change for fields with duplicate argument names

- **Where:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` and `:637-650`
- **Type:** (b) behaviour not asked for
- **Spec:** "simplify argument comparison" (it does not mention a change in results)

`main` matched each argument to the first one with the same name. The head compares the whole sorted list.

| Query | Conflicts on `main` | Conflicts on head |
|---|---|---|
| `{ f(a:1,a:2) f(a:1,a:2) }` | 1 | 0 |
| `{ f(a:1,a:1) f(a:1,a:2) }` | 0 | 1 |
| `{ f(a:1,a:1) f(a:1,b:1) }` | 0 | 1 |

**Why it matters:** The impact is low. Under the full rule set these documents are still rejected ("There can be only one argument named "a"."), so only the set of reported errors changes. It is visible to callers who run this rule on its own. The head's results are arguably better: identical fields no longer conflict, and the answer no longer depends on field order.

**Suggested fix:** Keep the new behaviour, but mention it in the commit or PR description and add a test. No existing test covers it.

### P3. A valid query can be rejected when argument names contain very large numbers (edge case)

- **Where:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:649`, through `sortValueNode` and `src/jsutils/naturalCompare.ts`
- **Type:** (c) implementation looks wrong
- **Spec:** "simplify argument comparison"

`main` matched names with `===`. The head relies on `naturalCompare` to put arguments in a consistent order. That helper parses digit runs as JS numbers, so names that differ only beyond 2^53 can compare as equal and keep their source order.

- **Input:** `{ f(a9007199254740992:1,a9007199254740993:2) f(a9007199254740993:2,a9007199254740992:1) }`, with both arguments defined in the schema
- **`main`:** valid, no errors under the full rule set
- **Head:** "Fields "f" conflict because they have differing arguments…"

**Why it matters:** This is a new false rejection of a valid document, but it needs argument names with digit runs of about 16 or more, so real-world impact is negligible. The weakness in `naturalCompare` was already there and already affected input object fields; this change extends it to argument names.

**Suggested fix:** It should not block the change. The fix belongs in `naturalCompare`, for example a plain string comparison as the tie-breaker.

## Summary

**Standards:** 2 findings, worst is S1 (untested behaviour change for duplicate argument names). **Spec:** 3 findings, worst is P1 (about 35x slower validation for 1000 repeated fields with no arguments).
