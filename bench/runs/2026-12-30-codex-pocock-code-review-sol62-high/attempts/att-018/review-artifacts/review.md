## Standards

No documented violations. Both files follow the package placement guidance in `CONTRIBUTING.md`. The following are judgment calls.

- **Possible Duplicated Code** — `packages/server/src/core/internals/utils.ts:21–30` Both fallback paths repeat `TWith extends any ? TWith : …`. The conditional distributes over `TWith`, so passing `never` skips the fallback and returns `never` despite the documented exception. Return `TWith` directly in both paths and correct the comment about `never`.

- **Possible Speculative Generality** — `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13–17` The test defines `voidWithMiddleware: t.procedure.use((opts) => opts.next()).query(() => { /* .. */ })` but never checks its inferred input or output. A change to either type could pass unnoticed. Assert the expected types for this procedure or remove the fixture.

- **Possible Duplicated Code** — `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:25–38` Both blocks repeat `expectTypeOf<Input>().toBeString()` and `expectTypeOf<Output>().toBeString()` for different procedure names. This is low priority because separate assertions make compiler errors easy to locate. Consider a shared assertion helper that checks each procedure independently.

## Spec

The new regression test passed focused type-checking for string inputs and outputs with and without middleware. The PR title and final commit supply the requirements.

- **A previous input of `never` prevents replacement** — `packages/server/src/core/internals/utils.ts:11` The final commit says “a non-never TWith type will entirely replace TType”. The outer `TType extends object` conditional distributes over `never` and evaluates no branches. A focused TypeScript check confirmed that assigning `42` to `Overwrite<never, number>` fails with TS2322 because the result is `never`. Handle `[TType] extends [never]` before distributing and add a type assertion that `Overwrite<never, number>` equals `number`.

**Summary** — Standards: 3 findings, worst is the duplicated fallback that obscures `never` behavior. Spec: 1 finding, `Overwrite<never, number>` loses the replacement type.
