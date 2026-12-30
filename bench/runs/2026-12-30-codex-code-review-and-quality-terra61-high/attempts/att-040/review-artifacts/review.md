## Review: fix(server): inference fix for inputs with middleware

### Context

The change makes `Overwrite` replace non-object types instead of mapping their properties, addressing string input inference through middleware. The new regression test checks inferred string inputs and outputs with and without middleware.

### Findings

No actionable findings.

### Five-axis assessment

- **Correctness:** The changed helper preserves key-wise overwriting for objects and returns the replacement for non-object types. The regression test checks the stated string case. The declared void procedure is not asserted in the new test.
- **Readability and simplicity:** The conditional branches and comments describe the intended behavior.
- **Architecture:** The change is localized to the existing shared type helper and its regression test; no dependencies were added.
- **Security:** No new runtime input handling or external data flow was introduced.
- **Performance:** No runtime performance change was identified.

### Verification

The checkout was clean before and after verification, and `HEAD` was the reviewed ref `review-head` at `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`. The tests package TypeScript check passed with the installed TypeScript compiler (`tsc --noEmit -p tsconfig.json`). The packet does not report an author test run or build. A full build and runtime suite were not run under the supplied execution allowance.

The condition-inversion experiment was not performed: the task does not explicitly permit testing a disposable copy in the private work directory, and the checkout must not be modified. Consequently, the test's ability to detect an inverted condition was not experimentally verified.

### Verdict

**Approve** — The change improves the reported inference behavior, and no blocking regression was identified within the verification limits above.
