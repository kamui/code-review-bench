## Review: OverlappingFieldsCanBeMergedRule: simplify argument comparison

### Context

This refactor compares field arguments by sorting and printing them as an input object. Argument order must not affect whether fields can be merged.

### Findings

**Required:** Use a total ordering for argument names before comparing them. `sortValueNode` uses `naturalCompare`, which converts digit runs to JavaScript numbers. Distinct names such as `a9007199254740992` and `a9007199254740993` compare equal because those numbers round to the same value. Consequently, two otherwise identical calls that provide these arguments in opposite orders retain different sort orders and are incorrectly reported as conflicting. Sort argument names with a comparator that distinguishes every distinct GraphQL name, and add a regression test with these names in reversed order. ([src/validation/rules/OverlappingFieldsCanBeMergedRule.ts:649](src/validation/rules/OverlappingFieldsCanBeMergedRule.ts#L649))

### Five axes

- **Correctness:** The ordering regression above rejects valid documents. The same comparator was already used for fields inside input object values; that separate behavior predates this change.
- **Readability and simplicity:** The replacement removes the bespoke argument comparison and is straightforward to follow.
- **Architecture:** Reusing the existing value sorting and printing utilities fits the current design, subject to the ordering issue above.
- **Security:** No distinct security issue identified in the changed code.
- **Performance:** No distinct performance issue identified in the changed code.

### Verification

The checkout was clean and `HEAD` was `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`, the reviewed ref; the merge base was `730d5af8e933235fd5aa312a00be465db0b8acf5`. The focused `OverlappingFieldsCanBeMergedRule` Mocha suite passed (46 tests). Existing tests cover ordinary argument reordering and reordered input object fields, but not the numeric-suffix case above. The condition inversion experiment was not performed because testing a disposable copy in the private work directory was not explicitly permitted. A build was not run, and the packet does not report the author's verification. No orphaned code was identified.

### Verdict

**Request changes** — Fix the argument ordering regression before merging.
