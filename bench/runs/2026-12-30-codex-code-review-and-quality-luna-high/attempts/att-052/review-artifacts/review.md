## Review: graphql/graphql-js#3457 — OverlappingFieldsCanBeMergedRule: simplify argument comparison

### Context

Reviewed the committed range `main...review-head` at clean ref `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19`. The change replaces per-argument matching with a sorted synthetic object representation, so argument order and nested input-object field order remain immaterial.

### Correctness

No findings. Existing tests cover differing values and names, omitted arguments, argument reordering, and nested input-object field reordering. The focused test file passed: 46 passing.

### Readability & Simplicity

The change removes the bespoke `sameArguments` and `stringifyValue` helpers and reuses the existing canonical value sorter and printer. The new helper makes the unordered argument comparison straightforward.

### Architecture

The implementation reuses `sortValueNode`, which already owns recursive value normalization, without introducing dependencies or moving validation behavior across module boundaries.

### Security

No security impact identified in this validation-only comparison change.

### Performance

No performance regression identified. The replacement sorts the argument fields and serializes one object; the previous helper searched the second argument list for each first-list argument.

### Verification

- Confirmed the checkout was clean at reviewed ref `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19` before running tests.
- Ran `./node_modules/.bin/mocha src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts`: 46 passing.
- The condition inversion experiment was not run because the task does not permit testing a disposable copy in the private work directory.

### Verdict

**Approve** — ready to merge.
