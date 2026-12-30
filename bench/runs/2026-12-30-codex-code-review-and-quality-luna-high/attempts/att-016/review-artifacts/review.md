## Review: graphql/graphql-js#3457 — OverlappingFieldsCanBeMergedRule: simplify argument comparison

### Context

Reviewed `main...review-head` at clean ref `efdbbcfacd92adb78e002f2b8a61f2a6a1504c19` (base `730d5af8e933235fd5aa312a00be465db0b8acf5`). The change replaces pairwise argument matching with canonical serialization of the arguments as an object value.

### Findings

No findings. No regressions were identified in the changed code.

### Five-axis review

- **Correctness:** For valid GraphQL documents, the new implementation preserves argument-order insensitivity and recursively ignores input-object field order while preserving list order and value distinctions. Existing cases cover reordered arguments, reordered input-object fields, differing values, and missing arguments.
- **Readability & simplicity:** The helper reuses `sortValueNode` and `print` to express structural argument equality in a compact form.
- **Architecture:** The change stays within the validation rule and reuses the existing canonical value sorter; it adds no dependency or abstraction outside the owning module.
- **Security:** No security-sensitive behavior or untrusted data boundary is changed.
- **Performance:** The prior comparison searched the second argument list for each first-list argument. Sorting and printing avoid that repeated search and do not introduce a material concern for this validation path.

### Verification

- Confirmed the checkout was clean and `HEAD` matched the reviewed ref before running verification; confirmed the same ref and clean status afterward.
- Ran `./node_modules/.bin/mocha src/validation/__tests__/OverlappingFieldsCanBeMergedRule-test.ts`: **46 passing**.
- `git diff --check main...review-head` passed.
- Did not run a build or broader test suite.
- The condition-inversion experiment was not performed because the execution policy allows it only when a disposable-copy experiment is explicitly permitted, and this task does not grant that permission.

### Verdict

**Approve** — the change simplifies argument comparison, preserves the relevant valid-document semantics, and the focused rule suite passes.
