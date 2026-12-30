## Review: trpc/trpc#5017 — fix(server): inference fix for inputs with middleware

### Context

Reviewed the committed range `main...review-head` at clean ref `review-head` (`7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`). The change updates `Overwrite` so non-object types are replaced instead of being expanded into mapped object types, and adds a regression test for string input and output inference through middleware.

### Correctness

The new conditional type handles the reported string case: when both sides are non-object types, `Overwrite` returns the replacement type directly. The regression test checks inferred input and output for both a plain string procedure and a string procedure with middleware. I found no concrete introduced correctness regression.

### Readability & Simplicity

The conditional branches are documented inline and keep the object key-overwrite behavior explicit. The added regression test uses type assertions that directly state the expected public inference.

### Architecture

`Overwrite` is already the shared internal utility used by procedure and middleware type composition. The change corrects that utility’s behavior without introducing another abstraction or dependency.

### Security

The change is limited to compile-time TypeScript types and test declarations. I found no security impact.

### Performance

The change affects compile-time type evaluation only. I found no runtime performance impact.

### Verification

- Confirmed `git status --short` was empty and `git rev-parse HEAD` matched the reviewed `review-head` ref before verification.
- `MISE_STATE_DIR=/tmp/trpc-review-mise ./node_modules/.bin/tsc --noEmit -p tsconfig.json` from `packages/tests` passed.
- The runtime Vitest suite was not run; the task packet identifies it as non-discriminating.
- The condition-inversion experiment was not run because the task packet does not explicitly permit testing a disposable copy in the private work directory.

### Verdict

**Approve** — the change improves type inference for middleware inputs and includes a focused regression test. No findings.
