## Review: trpc/trpc#5017 — fix(server): inference fix for inputs with middleware

### Context

The string regression test passes with and without middleware. The shared `Overwrite` change also alters how resolvers see context overrides.

### Findings

**Keep middleware context inference consistent with object spread** — `packages/server/src/core/internals/utils.ts:21–29`. With `initTRPC.context<{ userId: string }>().create()`, `.use(({ next }) => next({ ctx: undefined }))` now makes `ctx.userId` fail with TS18048. The base mapping preserved `userId`, and `procedureBuilder.ts:371–374` still spreads the override into the existing context. A string override also passes a new `const value: string = ctx` assignment even though the resolver receives an object. Keep the existing object merge for context and apply primitive replacement to `_input_in` and `_input_out` in `CreateProcedureReturnInput`. Add a type test that preserves `userId` through an undefined override.

**Optional:** Simplify the fallback branches in `packages/server/src/core/internals/utils.ts:9–30`. The outer conditional distributes over `TWith`, so `Overwrite<string, never>` still produces `never`, as it did on `main`. The new comment implies an exception that the `extends any` checks cannot implement. Return `TWith` directly in both fallback branches and remove the exception from the comment.

**Optional:** Assert the types of `voidWithMiddleware` in `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13–17`. The current assertions only read the two string procedures. Add a case checking that callers can omit input and that the inferred output is `void`.

### Five-axis assessment

- **Correctness** — String inference is fixed. Primitive context overrides introduce a type/runtime mismatch.
- **Readability** — The nested checks obscure how TypeScript handles `never`.
- **Architecture** — Procedure inputs and context have different merge rules. The procedure builder already handles them separately.
- **Security** — The diff adds no dependencies or runtime changes to validation or authorization.
- **Performance** — The helper is type-only. The change adds no runtime work.

### Verification

I reviewed local `main...review-head` at `review-head` `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b` with merge-base `2abb2d5cd19740be37272dac6ad7fdd36244ae54`. Both hashes differ from the packet. The two-file diff matches the manifest and line counts. `git status --short` was empty before and after verification. The evidence applies to the local range.

The clone’s TypeScript compiler passed `tsc --noEmit -p packages/tests/tsconfig.json`. A separate strict TypeScript check in the private work directory reproduced the context regression and compared it with the base mapped type. The packet supplied no author test or build results. I did not run a full build or runtime suite. The execution policy allowed scratch TypeScript only and gave no permission to test a mutated disposable checkout, so I skipped condition inversion.

### Verdict

**Request changes** — Preserve middleware context inference before merging.
