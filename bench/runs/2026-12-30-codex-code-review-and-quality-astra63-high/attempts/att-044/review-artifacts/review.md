## Review: OverlappingFieldsCanBeMergedRule: simplify argument comparison

### Verdict

**Request changes.** The refactor rejects a valid query when only the argument order changes.

### Findings

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:649` — **Preserve argument order independence for distinct names.** I reproduced a false conflict by reversing `a9007199254740992: 1` and `a9007199254740993: 2` between two calls to `f`. `sortValueNode` uses `naturalCompare`, which rounds these numeric suffixes to the same JavaScript number. The stable sort keeps each call’s original order, so the printed strings differ. This limitation already affected nested input fields. The base matched top-level arguments by exact name, so rejecting this valid query is a regression. Match arguments by exact name and normalize only their values, or break sort ties between distinct names lexically. Add this reversed pair to the argument-order tests.

**Consider:** `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:591` — **Skip printing empty argument lists.** For `n` identical argument-free selections, the pairwise loop at lines 488–498 now triggers `n(n−1)` calls to `print`, each of which sets up an AST visitor just to produce `{}`. The loop already existed, but the base made zero printer calls in this case. Return a constant for empty arguments before building the object at lines 641–649, and retain the early exit when argument counts differ.

### Five-axis review

- **Correctness** — The new comparison fails the reordered-name case above. The existing tests for differing names, values, counts and reordered input fields pass.
- **Readability** — One helper replaces the nested search and makes the comparison in `findConflict` easier to follow.
- **Architecture** — The conversion stays local to the rule and reuses the existing sorter and printer. No new dependencies or orphaned helpers remain.
- **Security** — I found no new security issue in the changed code.
- **Performance** — Sorting removes repeated name searches, but the new comparison also serializes both sides of every matching pair, including empty lists.

### Verification

I verified that `git status --short` was empty and `review-head` was at `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19` before and after testing. The merge base was `730d5af8e933235fd5aa312a00be465db0b8acf5`.

All 75 focused repository tests passed. In a separate Mocha test in the private work directory, reordered `a1` and `a2` passed. The long-suffix pair passed in the same order and failed in reverse order. I checked the base by source inspection. I did not run the full suite or build. I skipped condition inversion because the checkout was read-only and the task did not authorize testing a disposable copy.
