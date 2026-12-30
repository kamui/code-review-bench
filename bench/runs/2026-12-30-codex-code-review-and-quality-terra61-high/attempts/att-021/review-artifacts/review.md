## Review: fix(server): inference fix for inputs with middleware

No actionable findings.

### Context and review

The change preserves non-object types when middleware combines procedure parameters, addressing the reported string input inference problem. The added regression test checks inferred string inputs and outputs with and without middleware.

- **Correctness:** Reviewed the new test and the `Overwrite` callers in procedure and middleware composition. No introduced defect was identified. The existing object-key mapping behavior for arrays and other object types predates this change.
- **Readability and simplicity:** The branches and comments explain the intended distinction between object and non-object types.
- **Architecture:** The change remains in the shared type utility used by the affected callers; it adds no dependencies.
- **Security:** The diff changes TypeScript types and adds a type test; no runtime security change was identified.
- **Performance:** No runtime execution path changes.

### Verification

The checkout was clean and `HEAD` was the reviewed ref `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`. The tests package TypeScript compiler completed successfully with `--noEmit -p tsconfig.json`. The supplied packet does not state what verification the author ran.

The condition-inversion experiment was not performed: the execution policy does not explicitly permit testing a disposable copy. The runtime suite and a separate build were not run under the supplied execution allowance, so their results are unknown.

### Verdict

**Approve** — The change improves the reported inference case, and the review found no required changes.
