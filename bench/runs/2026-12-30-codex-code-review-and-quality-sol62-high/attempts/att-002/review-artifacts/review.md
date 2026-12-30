## Review: trpc/trpc#5017 — fix(server): inference fix for inputs with middleware

### Context

The new regression test checks that a string parser retains its input and output types through pass-through middleware. The change also affects context inference because both paths use `Overwrite`.

### Correctness

`packages/server/src/core/internals/utils.ts:21` — **Preserve root context fields when a middleware update is optional.** With a required `requestId` on the root context, `next({ ctx: condition ? { user } : undefined })` now makes `ctx.requestId` fail with TS18048 in the resolver. The new fallback replaces the entire context with `undefined` on one union branch. The runtime spreads the update into the existing context at `procedureBuilder.ts:373`, so `requestId` survives either branch. Keep the existing key-wise merge for context and apply primitive replacement to `_input_in` and `_input_out` in `CreateProcedureReturnInput`. Add a type test that reads `ctx.requestId` after an optional update.

### Readability & simplicity

`packages/server/src/core/internals/utils.ts:25` — **Consider:** Simplify the fallback and clarify `never` behavior. `Overwrite<string, never>` evaluates to `never` on both refs. The new comment implies an exception, but a distributive conditional on `never` skips both branches, so the `TType` fallback is unreachable. Return `TWith` directly in both non-object branches and document that `never` propagates. If retaining `TType` is intended, test `[TWith] extends [never]` before distribution.

`packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13` — **Nit:** Assert the `voidWithMiddleware` types. The test defines this procedure but only checks the two string procedures. A change to the inferred void result could pass unnoticed. Assert its inferred input and output against the expected types or a matching procedure without middleware.

### Architecture

Procedure inputs and middleware context have different merge rules. The procedure builder already tracks them separately, so it can select the appropriate rule without changing every caller of the shared helper. The diff adds no dependencies or orphaned helpers.

### Security

Runtime parsing, authorization and data handling are unchanged.

### Performance

The change affects compile-time inference only. It adds no per-request work.

### Verification

- I verified a clean `review-head` at `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b` before and after review. The merge-base with `main` was `2abb2d5cd19740be37272dac6ad7fdd36244ae54`. `git diff --check` passed.
- The repository compiler passed `tsc --noEmit -p packages/tests/tsconfig.json`, including the new string assertions. A separate strict TypeScript check reproduced TS18048 through the public procedure API. The equivalent merge using the base helper retained `requestId`. The `never` result predates this PR.
- The packet provides no author test or build results. The offline allowance covered focused type-checking only. I skipped condition inversion because the task did not authorize testing a disposable copy. The runtime suite and full build remain unverified.

### Verdict

**Request changes** — The string regression test passes, but the shared fallback breaks previously valid resolver access after an optional context update.
