## Review: trpc/trpc#5017 — fix(server): inference fix for inputs with middleware

### Context

The change preserves primitive inputs through middleware. The new test checks inferred string inputs and outputs both with and without middleware.

### Findings

**Preserve context keys across conditional middleware overrides** — `packages/server/src/core/internals/utils.ts:21–24` (regression). With a root context `{ userId: string }`, `next({ ctx: enabled ? { flag: true } : undefined })` now makes `ctx.userId` fail with TS18048 in the resolver. The base preserved `userId` on both branches. At runtime `procedureBuilder.ts:371–374` spreads the override into the existing context, so `undefined` leaves every key intact. Scope full replacement to input types and retain key-wise merging for context, or normalize nullish context overrides to `{}` before merging. Add a regression test that reads `ctx.userId` after this middleware.

**Nit:** `packages/server/src/core/internals/utils.ts:8–30` — The new `never` exception is unreachable. A distributive conditional over `never` yields `never`, so `Overwrite<string, never>` still resolves to `never`, as it did on the base. Remove the exception from the comment and collapse both `extends any` fallback chains to `TWith`.

**Optional:** `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13–17` — `voidWithMiddleware` has no assertions, so a change in its inferred signature can pass unnoticed. Assert its router input and output types alongside the string cases.

### Five-axis assessment

- **Correctness** — The string cases pass. The conditional context regression blocks approval.
- **Readability** — The redundant fallback branches obscure how TypeScript handles `never`.
- **Architecture** — Input replacement and context spread have different runtime rules. The shared helper applies the input rule to both.
- **Security** — Runtime validation and authorization paths are unchanged. The diff adds no dependencies or secrets.
- **Performance** — The implementation changes only types. The server does no additional runtime work.

### Verification

The checkout was clean on `review-head` at `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b` before verification and clean afterward. I reviewed `main...review-head` (two files, +57/−3).

The local TypeScript compiler passed `--noEmit -p packages/tests/tsconfig.json`. A separate strict TypeScript check in the private work directory reproduced TS18048 on the public procedure and the head helper composition. The equivalent base helper composition compiled.

The packet supplies no build or test results. I skipped the build and runtime suite under the execution policy. The policy allowed scratch TypeScript checks only, so I could not run the condition inversion experiment on a disposable checkout.

### Verdict

**Request changes** — Preserve required context fields across conditional middleware overrides before merging.
