# Thermo Nuclear Review: `trpc/trpc#5017`

Scope reviewed: committed diff `main...review-head` (`2abb2d5cd19740be37272dac6ad7fdd36244ae54..7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`) across `packages/server/src/core/internals/utils.ts` and `packages/tests/server/regression/issue-5020-inference-middleware.test.ts`.

All findings below were verified against the repository's TypeScript 5.1.3 compiler (`packages/tests/node_modules/.bin/tsc`).

---

## Findings

### 1. `Overwrite<any, TWith>` distributes `any` across `TType extends object`, breaking `initTRPC.context<any>()` in middlewares and resolvers

- **Priority:** High
- **Location:** `packages/server/src/core/internals/utils.ts:11-30`
- **Evidence:**
  Previously, `Overwrite<TType, TWith>` opened with `TType extends any ? TWith extends any ? { ... } : never : never`, so `Overwrite<any, {}>` and `Overwrite<any, { added: number }>` evaluated solely through the true branch to `{ [x: string]: any; [x: number]: any; [x: symbol]: any }`, allowing arbitrary property accesses on `ctx`.

  With the new definition starting with `TType extends object ? ... : TType extends any ? TWith extends any ? TWith : TType : never` (`utils.ts:11-30`), TypeScript distributes `TType = any` across **both** branches of `TType extends object`:
  - True branch: `{ [x: string]: any; [x: number]: any; [x: symbol]: any }`
  - False branch (`utils.ts:25-29`): `TWith`

  As a result, `Overwrite<any, {}>` evaluates to `{} | { [x: string]: any; [x: number]: any; [x: symbol]: any }`, and `Overwrite<any, { added: number }>` evaluates to `{ added: number } | { [x: string]: any; [x: number]: any; [x: symbol]: any }`.

  Tracing all call sites of `Overwrite` in `@trpc/server`:
  1. `MiddlewareFunction` (`packages/server/src/core/middleware.ts:135-137`) types `opts.ctx` as `Simplify<Overwrite<TParams['_config']['$types']['ctx'], TParams['_ctx_out']>>`. For any middleware created with `t.middleware(...)`, `deriveParamsFromConfig` (`packages/server/src/core/middleware.ts:120`) sets `_ctx_out: {}`. When a router uses `initTRPC.context<any>().create()` (or `initTRPC.context<typeof createContext>().create()` where `createContext` returns `any`), `opts.ctx` becomes `{} | { [x: string]: any; [x: number]: any; [x: symbol]: any }`.
  2. `CreateProcedureReturnInput` (`packages/server/src/core/internals/procedureBuilder.ts:38`), `MiddlewareBuilder.unstable_pipe` (`packages/server/src/core/middleware.ts:65`), `CreateMiddlewareReturnInput` (`packages/server/src/core/middleware.ts:103`), and `ResolveOptions` (`packages/server/src/core/internals/utils.ts:70-72`) similarly pass `any` as `TType` into `Overwrite`.
- **Failure / Break:**
  This is a direct breaking regression for any user with an `any`-typed root context (`initTRPC.context<any>().create()` or an untyped `createContext`). Accessing any root context property (`ctx.user`, `ctx.session`, etc.) inside `t.middleware(...)`, inside a procedure using `t.middleware(...)`, inside `unstable_pipe(...)`, or after an inline `.use(({ next }) => next({ ctx: { added: 1 } }))` now fails compilation with `TS2339: Property '...' does not exist on type '{}'` (or `type '{ added: number }'`). Confirmed via `tsc`: all of these cases compiled cleanly under the previous `Overwrite` and fail with `TS2339` after this PR.

---

### 2. `Overwrite<TObj, TWith>` replaces an object `TType` with non-object `TWith` (`unknown`, `undefined`, `null`), breaking optional/nullable middleware context spreads and default `ProcedureParams`

- **Priority:** High
- **Location:** `packages/server/src/core/internals/utils.ts:11-24`
- **Evidence:**
  Previously, `Overwrite` mapped over `keyof TType | keyof TWith`. Because `keyof unknown`, `keyof undefined`, and `keyof null` are all `never`, `Overwrite<{ reqId: string }, unknown>`, `Overwrite<{ reqId: string }, undefined>`, and `Overwrite<{ reqId: string }, null>` all preserved `{ reqId: string }`, and `Overwrite<{ reqId: string }, { userId: string } | undefined>` evaluated to `{ reqId: string; userId: string } | { reqId: string }`.

  In the modified implementation (`utils.ts:12, 21-24`), when `TType extends object` is true and `TWith extends object` is false, the branch falls through to `TWith extends any ? TWith : never`, discarding `TType` entirely and returning `TWith`:
  - `Overwrite<{ reqId: string }, { userId: string } | undefined>` now evaluates to `{ reqId: string; userId: string } | undefined`.
  - `Overwrite<{ reqId: string }, { userId: string } | null>` now evaluates to `{ reqId: string; userId: string } | null`.
  - `Overwrite<{ reqId: string }, unknown>` now evaluates to `unknown`, which `Simplify<unknown>` reduces to `{}`.

  Tracing how `@trpc/server` uses `Overwrite` for context:
  1. At runtime, `createProcedureCaller` (`packages/server/src/core/internals/procedureBuilder.ts:371-374`) merges middleware context via object spread: `{ ...callOpts.ctx, ...nextOpts.ctx }`. In JavaScript, spreading `undefined`, `null`, or a falsy primitive into an object preserves all properties of `callOpts.ctx` (`{ ...{ reqId }, ...undefined }` is `{ reqId }`). Because `MiddlewareFunction`'s `next` signature (`packages/server/src/core/middleware.ts:145`) leaves `<$Context>(opts: { ctx: $Context })` unconstrained, middlewares can pass `{ userId: string } | undefined`, `{ userId: string } | null`, or `unknown` to `next({ ctx })`.
  2. `ProcedureParams` (`packages/server/src/core/procedure.ts:26-28`) defaults `TContextOut = unknown`. `ResolveOptions<ProcedureParams<MyConfig>>` (`packages/server/src/core/internals/utils.ts:69-72`) evaluates `Simplify<Overwrite<TParams['_config']['$types']['ctx'], unknown>>`.
- **Failure / Break:**
  This is a breaking type regression and a runtime/type mismatch:
  - Middlewares passing an optional/nullable context object to `next({ ctx: maybeExtra })` now poison downstream `ctx` with `| undefined` or `| null`, breaking property access on existing root context fields (`TS18048: 'ctx' is possibly 'undefined'` / `TS18047: 'ctx' is possibly 'null'`) even though `ctx` is guaranteed to remain an object containing the root context at runtime.
  - `ResolveOptions<ProcedureParams<MyConfig>>['ctx']` and middlewares passing `unknown` context erase the entire root context type to `{}` (`TS2339: Property 'reqId' does not exist on type '{}'`). Confirmed via `tsc`: all of these cases compiled cleanly under the previous `Overwrite` and fail after this PR.

---

### 3. `TType extends object` / `TWith extends object` still mangles non-plain object inputs (tuples, arrays, branded primitives, built-in objects, functions, and class instances) under middleware

- **Priority:** Medium
- **Location:** `packages/server/src/core/internals/utils.ts:11-20`
- **Evidence:**
  The PR aims to prevent `CreateProcedureReturnInput` (`packages/server/src/core/internals/procedureBuilder.ts:39-44`) from mangling non-plain-object inputs when `.use((opts) => opts.next())` evaluates `Overwrite<T, T>`. However, in TypeScript, `extends object` is true for every non-primitive type—including arrays, tuples, `Date`, `Set`, `Map`, `RegExp`, `Uint8Array`, `FormData`, functions, classes, and intersections of primitives with brand objects (`z.string().brand<...>()`). All of these still enter the key-by-key mapped type at `utils.ts:14-20`.

  Tracing these through `CreateProcedureReturnInput`, `inferRouterInputs`, `inferRouterOutputs`, and `Serialize` (`packages/server/src/shared/internal/serialize.ts:22-33`) and verifying with `tsc`:
  1. **Tuples (`z.tuple([z.string(), z.number()])`)**: `Overwrite<[string, number], [string, number]>` turns the tuple into `{ [x: number]: string | number; [Symbol.iterator]: ...; 0: string; ... }`. This mangled type fails the tuple check `T extends [unknown, ...unknown[]]` in `Serialize` (`serialize.ts:30`) and falls through to `readonly (infer U)[]` (`serialize.ts:31`), degrading the inferred client output type from `[string, number]` to `(string | number)[]`. Destructuring `const [s, n] = await client.tuple.query(['a', 1])` then fails compilation with `TS2322: Type 'string | number | undefined' is not assignable to type 'string'` / `'number'`.
  2. **Branded primitives (`z.string().brand<'UserId'>()`, `z.number().brand<'Cents'>()`)**: `string & { [BRAND]: ... }` satisfies `extends object`, so `Overwrite` produces `{ [x: number]: string; charAt: ...; [BRAND]: ... }`—the exact mangled string/number object shape this PR aimed to fix. Inside the resolver, `const s: string = input` and `const n: number = input` fail with `TS2322`.
  3. **Arrays and built-in objects (`z.array(z.string())`, `readonly string[]`, `z.date()`, `z.set(...)`, `z.map(...)`, `z.instanceof(FormData)`)**: `inferRouterInputs` (and `inferRouterOutputs` when a data transformer is configured) are still mangled into giant mapped object types enumerating all prototype methods instead of preserving `string[]`, `Date`, `Set<string>`, `Map<string, number>`, or `FormData`.
  4. **Functions (`z.function(...)`)**: `keyof ((a: string) => number)` is `never`, so `Overwrite` strips the call signature completely to `{}`; calling `input('hello')` in the resolver fails with `TS2349: This expression is not callable. Type '{}' has no call signatures`.
  5. **Class instances with private/protected members (`z.instanceof(MyClass)` or class context)**: the mapped type drops private/protected fields, breaking nominal assignability (`TS2741: Property '...' is missing`).
- **Failure / Break:**
  Incomplete fix for the PR's stated goal: adding `.use((opts) => opts.next())` still corrupts inferred types for common non-plain-object inputs, causing immediate compile-time failures for tuples (on client output destructuring), Zod branded strings/numbers, functions, and classes with private members, and mangled types for arrays, `Date`, `Set`, and `Map`.

---

### 4. `Overwrite<TType, never>` always resolves to `never` instead of `TType`, contradicting the JSDoc and leaving unreachable branches

- **Priority:** Low
- **Location:** `packages/server/src/core/internals/utils.ts:6-30`
- **Evidence:**
  The new JSDoc (`utils.ts:8-9`) documents: *"Otherwise it will overwrite the entire TType with TWith, unless TWith is never."* The code also includes two `TWith extends any` guards (`utils.ts:21` and `utils.ts:26`) with inconsistent false branches (`: never` at line 24 vs `: TType` at line 29).

  However, because `TWith` is a naked type parameter in distributive conditional types (`TWith extends object` at line 12 and `TWith extends any` at line 26), instantiating `TWith = never` distributes over the empty union and short-circuits directly to `never` without evaluating either branch. Both `TWith extends any` checks and their false branches (`utils.ts:24` and `utils.ts:29`) are unreachable dead code (and similarly `TType extends any` at line 25 / `: never` at line 30 cannot catch `TType = never` because line 11 already distributed over `TType`). Confirmed with `tsc`: both `Overwrite<{ a: string }, never>` and `Overwrite<string, never>` evaluate to `never`, not `{ a: string }` or `string`.
- **Failure / Break:**
  `Overwrite` violates its own documented contract for `TWith = never` (requiring a non-distributive check such as `[TWith] extends [never] ? TType : ...` to preserve `TType`) and leaves misleading, unreachable fallback branches in the core utility type.
