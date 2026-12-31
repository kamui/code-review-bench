packages/server/src/core/internals/utils.ts:L11-30: 🔴 bug: `any` `TType` now takes both conditional branches, so bare `TWith` joins the union. With `context<any>()`, `next({ ctx: { user: 1 } })` then `ctx.foo` is a type error (compiles on `main`); `any` ctx from an earlier `next()` breaks the same way. Handle `any` `TType` before `TType extends object`.

packages/server/src/core/internals/utils.ts:L11-20: 🟡 risk: arrays, tuples and `Date` pass `extends object`, so `.input(z.array(z.string())).use(...)` still infers a mapped object of array members, not `string[]` (also true on `main`). Return `TWith` as is for arrays and built-ins such as `Date` before key-by-key mapping.

packages/server/src/core/internals/utils.ts:L9: 🔵 nit: "unless TWith is never" is wrong: `TWith` distributes, so `Overwrite<X, never>` is `never`, not `X`, and the `: TType` fallback on L29 never yields `TType`. Fix the comment, or wrap as `[TWith] extends [never] ? TType : ...` if keeping `TType` is intended.

packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L13-17: 🔵 nit: `voidWithMiddleware` is declared but never asserted. Add input/output `expectTypeOf` checks for it, or remove it.
