## Standards

No documented-standard violations found. Both findings are judgment calls.

- **Possible Speculative Generality** at `packages/server/src/core/internals/utils.ts:21–30`. Both fallbacks repeat `TWith extends any ? TWith`, and one adds `TType extends any`. The outer conditionals already distribute over unions, so these checks obscure which branches are reachable. Return `TWith` directly in both fallbacks and handle any intended `never` exceptions before distribution.

- **Possible Speculative Generality** at `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13–17`. The router defines `voidWithMiddleware: t.procedure.use((opts) => opts.next())`, but the test only checks the two string procedures. A change in the inferred void output could pass unnoticed. Assert that `AppRouterOutputs['voidWithMiddleware']` is `void` or remove the unused procedure.

## Spec

The tests package passed `tsc --noEmit`, including the string middleware regression. A focused compiler check confirmed that both cases below resolve to `never`.

- **A `never` source drops a valid replacement** at `packages/server/src/core/internals/utils.ts:11–12`. The final commit says “a non-never TWith type will entirely replace TType.” The outer `TType extends object` distributes over `never`, so `Overwrite<never, number>` resolves to `never` and rejects `1`. Check `[TType] extends [never]` before distributing and return `TWith` in that case.

- **The documented `never` fallback is unreachable** at `packages/server/src/core/internals/utils.ts:26–29`. The new comment promises an exception “unless TWith is never.” For `Overwrite<string, never>`, `TWith extends any` distributes over an empty union, so TypeScript returns `never` and rejects `"str"` before it can reach the `TType` fallback. Check `[TWith] extends [never]` before the object checks and return `TType` to preserve the original type.

**Summary** — Standards had 2 findings, chiefly the redundant fallback checks. Spec had 2 findings, chiefly the loss of a valid replacement when the source is `never`.
