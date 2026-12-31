## Standards

No documented standard violations found. Both findings are judgment calls.

**Possible Duplicated Code** — `packages/server/src/core/internals/utils.ts:21–29` (judgment call)

Both fallback branches repeat `TWith extends any ? TWith`. The extra conditionals obscure which branches TypeScript can reach. Return `TWith` directly in both fallbacks to preserve current behavior.

**Possible Duplicated Code** — `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:26–38` (judgment call)

The `str` and `strWithMiddleware` blocks repeat `expectTypeOf<Input>().toBeString()` and `expectTypeOf<Output>().toBeString()`. A change to the expected type requires updating both blocks. Share the assertion pair while checking each procedure separately so a union cannot hide a failing case.

## Spec

The tests project passed `tsc --noEmit`, including the string input and output assertions with and without middleware. Focused TypeScript checks confirmed both edge cases below.

**A `never` source drops the replacement** — `packages/server/src/core/internals/utils.ts:11` (low)

The final commit says “a non-never TWith type will entirely replace TType”. `Overwrite<never, number>` still resolves to `never` because `TType extends object` distributes over an empty union. This pre-existing edge case leaves the stated replacement rule partially implemented. Handle `[TType] extends [never]` before distributing and add a type assertion for `Overwrite<never, number>`.

**The documented `never` exception has no effect** — `packages/server/src/core/internals/utils.ts:21–29` (low)

The final commit limits replacement to “a non-never TWith type”. The new comment says “unless TWith is never”, but `Overwrite<string, never>` resolves to `never`. The conditional distributes over `never` and skips the `: TType` fallback. If the exception should preserve `TType`, check `[TWith] extends [never]` before distributing and test both object and primitive sources. Otherwise document the `never` result and remove the unreachable fallback.

**Summary** — Standards · 2 findings, worst is the duplicated fallback logic. Spec · 2 findings, worst is losing a non-`never` replacement when the source is `never`.
