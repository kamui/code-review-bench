# Code review: `main...review-head`

One commit, `efdbbcfa` "OverlappingFieldsCanBeMergedRule: simplify argument comparison", changing one file. No originating issue text was available, so the Spec axis used the commit title as the stated intent. The rule's test file passes (46/46).

Running the tests wrote a git-ignored Babel cache to `node_modules/.cache` in the clone. I removed it; the checkout is clean and still at `efdbbcfa`.

## Standards

**No findings:** no hard violations and no baseline smells worth raising in `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`.

Documented standards checked (`.github/CONTRIBUTING.md`):

- **"Avd abbr wrds."**: `args`, `argNode` and `inputObjectWithArgs` follow names already used in `src`, so this is not a breach.
- **"If you've added code, add tests"**: this is a refactor. Existing tests cover identical, reordered, added, missing and differing arguments.
- **"only changes which comply with this spec"**: arguments are still compared without regard to order.

Baseline smells considered and rejected:

- **Duplicated Code**: the change removes duplication.
- **Mysterious Name**: the new names say what they do.
- **Primitive Obsession**: comparing printed strings was already the approach here.

Formatting, lint, types and coverage were skipped as tooling-enforced, and those tools were not run.

## Spec

The intent is met: `sameArguments` and `stringifyValue` are replaced by one string comparison, and nothing outside that comparison is touched. Nothing is missing or partial. Each finding below is against the spec line "OverlappingFieldsCanBeMergedRule: simplify argument comparison". The behaviour and timings were measured on copies of base and head.

### 1. (c) Large slowdown on repeated fields

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591`, `637-650`

**Cause:** base compared argument counts first, so fields without arguments never reached `print`. Head builds, sorts and prints a synthetic object twice for every field pair, and the number of pairs grows quadratically.

**Why it matters:** validation runs on untrusted queries, so this makes a cheap denial-of-service query much more effective. A simplification shouldn't cost this.

Validating with only this rule:

| Query | Base | Head |
|---|---|---|
| `{ f f … }`, 1,000 fields | ~95 ms | ~2,800 ms |
| `{ f f … }`, 2,000 fields | ~285 ms | ~11,600 ms |
| `{ f(a:1,b:2) … }`, 400 fields | ~1,150 ms | ~2,400–3,400 ms |

**Suggested fix:** restore the length check before stringifying: equal if both are empty, different if the lengths differ. Caching the string per `FieldNode` would also help fields with arguments.

### 2. (b) Results change for duplicate argument names (minor)

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591`

The title suggests a pure refactor, but this rule's output differs:

| Query | Base | Head |
|---|---|---|
| `{ f(a:1,a:2) f(a:1,a:2) }` | conflict | no conflict |
| `{ f(a:1,a:1) f(a:1,b:2) }` | no conflict | conflict |

**Why it matters:** head is arguably more correct in both cases. `UniqueArgumentNamesRule` still rejects these queries under the default rules, so only the error list changes, or the result when this rule runs alone.

**Suggested fix:** no code change needed. Mention it in the commit message and optionally add a test.

### 3. (c) False conflict for some very long numeric names (negligible)

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:649`

**Cause:** equality now depends on `naturalCompare` giving distinct names a consistent order. It returns 0 for equal-length names whose numbers collide above 2^53.

**Why it matters:** `f(a9007199254740992:1, a9007199254740993:2)` against the same arguments in reverse order gives no conflict on base and a conflict on head.

**Suggested fix:** not worth blocking on. If wanted, add a plain string tie-break in `naturalCompare`.

## Summary

Standards: 0 findings. Spec: 3 findings, the worst being the large slowdown on repeated fields (#1).
