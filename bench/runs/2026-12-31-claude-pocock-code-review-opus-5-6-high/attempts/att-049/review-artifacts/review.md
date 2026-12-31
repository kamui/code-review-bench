# Code review: `main...review-head`

One commit (`efdbbcfa`, "OverlappingFieldsCanBeMergedRule: simplify argument comparison"), one file changed.

## Standards

No hard violations. There are two judgement calls against documented standards, and no baseline smells worth raising.

### 1. Results change for duplicate argument names, with no test

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591`, `637-650` · judgement call, low severity · `.github/CONTRIBUTING.md`, "Getting Started" step 4: "If you've added code, add tests."

```ts
if (stringifyArguments(node1) !== stringifyArguments(node2)) {
```

The old code looked arguments up by name with `find`, so it only saw the first of any duplicates. The new code compares the full sorted list. With only this rule enabled:

| Query | Conflicts on `main` | Conflicts on head |
|---|---|---|
| `{f(a:1,a:2) f(a:1,a:2)}` | 1 | 0 |
| `{f(a:1,a:1) f(a:1,b:2)}` | 0 | 1 |

**Why it matters:** The commit is titled "simplify", but it does not strictly preserve behaviour, and no test records the new results. Both new results are improvements. The impact is small because `UniqueArgumentNamesRule` already rejects these documents, so only the list of reported errors changes. This is not a hard breach, because the commit is a refactor and existing tests cover added, missing, conflicting and reordered arguments.

**Suggested fix:** Add a test for the two rows above, or mention the change in the commit message.

### 2. Abbreviated names in the new helper

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:639`, `641`, `643` · judgement call, very low severity, optional · `.github/CONTRIBUTING.md`, "Coding Style": "Avd abbr wrds."

```ts
const args = /* c8 ignore next */ fieldNode.arguments ?? [];

const inputObjectWithArgs: ObjectValueNode = {
  ...
  fields: args.map((argNode) => ({
```

**Why it matters:** The removed helper spelled these names out (`arguments1`, `argument1`), so the new one moves slightly away from the written rule. However, `args` and `argNode` are common in neighbouring rules, and the replaced lines already used `args1` and `args2`.

**Suggested fix:** None needed. For strict adherence, use `argumentNodes`, `argumentNode` and `inputObjectWithArguments`.

## Spec

No originating issue text or spec document was available, so this axis used the author's commit title as the only stated intent. The change does what the title says, and nothing it asked for is missing.

### 1. Every compared field pair now pays for a build, sort and print, even with no arguments

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591`, `637-650` · behaviour not asked for · Spec: "OverlappingFieldsCanBeMergedRule: simplify argument comparison"

`main` returned early when argument counts differed, and printed nothing when both fields had no arguments. Head builds a synthetic `ObjectValueNode`, sorts it and runs `print` (a full AST visit) twice per pair.

One selection set repeating the same field 400 times (about 80,000 pairs), running only this rule. Each version ran twice on one machine, so the figures are indicative:

| Field | `main` | head |
|---|---|---|
| `f` (no arguments) | 26 / 14 ms | 462 / 492 ms |
| `f(a: 1, b: 2)` | 1223 / 1130 ms | 3504 / 3218 ms |

**Why it matters:** The rule compares fields in pairs, so the cost grows quadratically with repeated response names, and validation runs on client-supplied documents. The title gives no hint of a slowdown. Ordinary queries with few repeated fields will barely notice.

**Suggested fix:** Skip the stringify when both argument lists are empty, and treat differing counts as a conflict straight away. That restores the cheap no-argument path but not the cost with arguments. Caching the string per `FieldNode`, for example in a `WeakMap`, would address both.

### 2. Results change for fields with duplicate argument names

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591`, `641-649` · behaviour not asked for, minor · Spec: "OverlappingFieldsCanBeMergedRule: simplify argument comparison"

The number of errors from this rule changes in two cases:

| Document | `main` | head |
|---|---|---|
| `{ f(a: 1, a: 2) f(a: 1, a: 2) }` | 1 | 0 |
| `{ f(a: 1, a: 1) f(a: 1, b: 1) }` | 0 | 1 |

**Why it matters:** Very little. Head is more correct in both cases, and the unique-argument-names rule still rejects both documents. Only the error list changes, not overall validity.

**Suggested fix:** No code change needed. Mention it in the commit message, and optionally add a test.

### 3. Reordered arguments can falsely conflict when names differ only in a very large number

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:649` · looks implemented but wrong in a theoretical case; no action needed · Spec: "OverlappingFieldsCanBeMergedRule: simplify argument comparison"

`naturalCompare` treats two names as equal if they differ only in a number too large for exact floating point, so sorting leaves them in source order. With arguments `a90071992547409921` and `a90071992547409920`, swapping their order gives 0 errors on `main` and 1 on head.

**Why it matters:** A valid document is rejected, but only with names too contrived to hold up this change. The limitation is in `naturalCompare`, not in this diff.

**Suggested fix:** None proposed.

## Verification

- `OverlappingFieldsCanBeMergedRule-test.ts` passes on head (46 tests). The full `npm test`, lint and type check were not run.
- I reran the old and new rules side by side. The duplicate-argument and large-number results reproduced exactly. The slowdown also reproduced: 12-19 ms against 438-464 ms with no arguments, and about 1.1 s against 1.9-3.0 s with two.

## Summary

Standards: 2 findings, the worst being the untested change in results for duplicate argument names. Spec: 3 findings, the worst being the added cost for every compared field pair, even with no arguments.
