`packages/server/src/core/internals/utils.ts:L21-23`: 🔴 bug: new regression: non-object `TWith` now replaces object `TType`, so `next({ ctx: maybeUndefined })` makes `ctx` possibly `undefined`, and an `unknown` ctx drops root keys. Runtime spreads over the old ctx and keeps them; `main` typed both correctly. Keep `TType` for `undefined`/`unknown` `TWith` in the `_ctx_out` merge (separate alias if inputs need replace semantics).

`packages/server/src/core/internals/utils.ts:L11-12`: 🔴 bug: branded primitives (`z.string().brand<'Id'>()`) and function types count as `object`, so `.use()` still key-maps them: branded input isn't assignable to `string`, functions lose their call signature. Return `TWith` for `string | number | boolean | bigint | symbol | Function` before the `object` check.

`packages/server/src/core/internals/utils.ts:L9`: 🔵 nit: "unless TWith is never" is wrong: `TWith = never` distributes to `never`, so `: TType` on L29 is unreachable. Fix the comment and drop the dead `TWith extends any` checks, or guard with `[TWith] extends [never] ? TType` if that's the intent.

`packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L13-17`: 🔵 nit: `voidWithMiddleware` is declared but never asserted, and only plain `z.string()` is covered. Assert its input/output types and add branded-string and `next({ ctx })` optional/`unknown` cases.
