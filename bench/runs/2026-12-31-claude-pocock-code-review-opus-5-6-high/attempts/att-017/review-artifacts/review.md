# Code review: `main...review-head`

One commit, `efdbbcfa` "OverlappingFieldsCanBeMergedRule: simplify argument comparison", changing one file. Nothing blocking was found.

## Standards

No hard violations of documented standards, one judgement call, and no baseline smells.

### S1. Behaviour change with no test (judgement call, low severity)

- **Location:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 591 and 637–650 (`stringifyArguments`)
- **Standard:** `.github/CONTRIBUTING.md`, "Getting Started" step 4: "If you've added code, add tests."

The commit is titled "simplify argument comparison" and changes no tests. However, the new comparison gives different results from the old `sameArguments` when a field repeats an argument name. Running this rule alone on both revisions, with `type Query { f(x: Int, y: Int): Int }`:

| Query | Errors on base | Errors on head |
|---|---|---|
| `{ f(x:1,x:2) f(x:1,x:2) }` | 1 | 0 |
| `{ f(x:1,x:1) f(x:1,y:2) }` | 0 | 1 |
| `{ f(x:1,y:2) f(x:1,x:1) }` | 1 | 1 |
| `{ f(x:1,y:2) f(y:2,x:1) }` (control) | 0 | 0 |

**Why it matters:** The head results are better: identical fields no longer conflict, and the result no longer depends on field order (rows 2 and 3). Nothing in the suite records this, so a later refactor could undo it unnoticed. The impact is small because repeated argument names are already invalid under the separate unique-argument-names rule, so this is not called a hard violation. A maintainer could reasonably treat the commit as a refactor covered by existing tests.

**Suggested fix:** Add one or two cases to `src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts`, based on the first two rows. Alternatively, mention the change in the commit or PR description.

**Checked, nothing to report:** spec compliance ("Considered Changes"), naming and abbreviations, other coding style rules, and the full smell baseline.

## Spec

**Spec source:** the packet has no originating issue text or PR description. The only author-stated requirement is the commit title, "OverlappingFieldsCanBeMergedRule: simplify argument comparison", so that sentence was used as the whole spec.

The spec is met. On 20,000 random field pairs with unique argument names, the base and head rules gave the same result every time.

**(a) Missing or partial requirements:** none.

**(b) Behaviour that wasn't asked for:** both items read "simplify" as "keep behaviour and cost the same", which the title doesn't say explicitly.

### B1. Fields without arguments lose the cheap path (low severity)

- **Spec line:** "simplify argument comparison"
- **Location:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 591 and 637–650

The old code made no `print` calls when both fields had no arguments, and returned early when the argument counts differed. The new code always builds, sorts and prints an object for both nodes, for every compared pair. Median of 5 runs of this rule alone, on one field repeated 400 times in a selection set (about 80k pairs):

| Field | Old | New |
|---|---|---|
| `f` | 9 ms | 432 ms |
| `f(a:1)` | 543 ms | 1924 ms |
| `f(a:1,b:2,i:{a:1,b:2})` | 4967 ms | 7473 ms |

**Why it matters:** Pair comparison is quadratic in the number of repeated fields, and this rule runs on client-supplied queries. This is a synthetic stress case, and the old code was already slow when arguments were present. Ordinary queries with few repeated fields should barely notice.

**Suggested fix:** Optional: return early when the argument counts differ or are both zero, or compute the string once per node.

### B2. Results change when an argument name is repeated in one field (low severity)

- **Spec line:** "simplify argument comparison"
- **Location:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 591 and 637–650

| Input | Old rule | New rule |
|---|---|---|
| `{ f(a:1,a:2) f(a:1,a:2) }` | conflict | no conflict |
| `{ f(a:1,a:1) f(a:1,b:2) }` | no conflict | conflict |

**Why it matters:** Very little. These documents are already invalid under `UniqueArgumentNamesRule`, and with all specified rules on they are rejected both before and after. Only the extra "differing arguments" error changes. A caller running this rule alone would see a different verdict. The new results are arguably more correct, because the old lookup only found the first argument with a given name.

**Suggested fix:** No code change needed. A mention in the PR description would help.

**(c) Implemented but looks wrong:** no practical defect, one nit.

### C1. Equality now depends on `naturalCompare` ordering distinct names (nit, theoretical only)

- **Spec line:** "simplify argument comparison"
- **Location:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, line 649

Equality now depends on `sortValueNode` putting arguments in a consistent order. `naturalCompare` returns 0 for some distinct names containing numbers above 2^53, so their order isn't normalised. For `{ f(a9007199254740992:1,a9007199254740993:2) f(a9007199254740993:2,a9007199254740992:1) }`, the old rule reports no conflict and the new rule reports a conflict.

**Why it matters:** Only for argument names nobody is likely to write. This should not hold up the PR.

**Suggested fix:** Any fix belongs in `naturalCompare`, not in this file.

## Verification

`OverlappingFieldsCanBeMergedRule-test.ts` passes on head (46 tests). The full test suite, type check and linters were not run.

## Summary

Standards: 1 finding, the worst being the untested behaviour change for repeated argument names (S1, low). Spec: 3 findings, the worst being the lost cheap path for fields without arguments (B1, low).
