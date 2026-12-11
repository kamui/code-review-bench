# Thermo Nuclear Review — `trpc/trpc#5017`

Scope: `2abb2d5cd19740be37272dac6ad7fdd36244ae54..7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`
Changed files:
- `packages/server/src/core/internals/utils.ts` (+17 / -3)
- `packages/tests/server/regression/issue-5020-inference-middleware.test.ts` (+40 / -0)

---

## Findings

### 1. `Overwrite` wipes out or corrupts context and concatenated input types when `TWith` is `unknown`, `undefined`, or `null`

- **Priority:** High
- **File:** `packages/server/src/core/internals/utils.ts` (lines 11–30)
- **Evidence:**
  Before this PR, `Overwrite<TType, TWith>` always mapped over `keyof TType | keyof TWith`. Because `keyof unknown`, `keyof undefined`, and `keyof null` are all `never`, passing `unknown`, `undefined`, or `null` as `TWith` against an object `TType` preserved every property of `TType` (e.g., `Overwrite<{ req: string }, unknown>` evaluated to `{ req: string }`, and `Overwrite<{ req: string }, { user: string } | undefined>` evaluated to `{ req: string; user: string } | { req: string }`).

  In the new implementation (`packages/server/src/core/internals/utils.ts:11-24`), when `TType extends object` is true and `TWith` is `unknown`, `undefined`, or `null`, `TWith extends object` is false and evaluation falls through to `TWith extends any ? TWith : never`, replacing the entire `TType` with `TWith`.

  Tracing all callers of `Overwrite` across `@trpc/server` (verified with the repo's TypeScript 5.1.3 compiler):
  1. **Always-throwing middlewares, `Promise<any>` middlewares, `MiddlewareFunction<any, ProcedureParams>`, and `next({ ctx: unknown })`:** `ProcedureBuilder.use` (`packages/server/src/core/internals/procedureBuilder.ts:141-145`) infers `$Params extends ProcedureParams`, where `ProcedureParams` defaults `TContextOut = unknown` (`packages/server/src/core/procedure.ts:28`). When a middleware unconditionally throws (return type `never`) or returns `Promise<any>`, TypeScript falls back to the constraint `ProcedureParams` (`_ctx_out: unknown`). `CreateProcedureReturnInput` (`procedureBuilder.ts:38`) computes `_ctx_out: Overwrite<TPrev['_ctx_out'], unknown>` which is now `unknown`. Both `ResolveOptions` (`utils.ts:70-72`) and `MiddlewareFunction` (`packages/server/src/core/middleware.ts:135-137`) then compute `Simplify<Overwrite<RootCtx, unknown>>` = `Simplify<unknown>` = `{}`. The same erasure occurs in `MiddlewareBuilder.unstable_pipe` (`middleware.ts:65, 103`).
  2. **Optional or nullable context objects passed to `next({ ctx })`:** `MiddlewareFunction`'s `next` overload (`middleware.ts:145`) accepts an unconstrained `<$Context>(opts: { ctx: $Context })`, and at runtime `createProcedureCaller` (`procedureBuilder.ts:371-374`) shallow-spreads `{ ...callOpts.ctx, ...nextOpts.ctx }`, where spreading `undefined` or `null` is a no-op that preserves `callOpts.ctx`. Previously, `next({ ctx: maybeSession })` with `maybeSession: { user: string } | undefined` (or `| null`) produced `ctx: { req: string; user: string } | { req: string }`. Now `Overwrite` produces `{ req: string; user: string } | undefined` (or `| null`), directly contradicting runtime behavior.
  3. **`unstable_concat` with optional object inputs:** In `procedureBuilder.ts:41, 44, 150-154`, concatenating a procedure with required object input `{ a: string }` and one with optional object input `{ b: number } | undefined` now resolves `_input_in` / `_input_out` to `{ a: string; b: number } | undefined` instead of `{ a: string; b: number } | { a: string }`.
- **Failure / Breakage:**
  Existing TypeScript code that compiled cleanly on `main` now fails type-checking:
  - Downstream middlewares and `.query()` / `.mutation()` resolvers after an always-throwing, `Promise<any>`, or `ctx: unknown` middleware lose all root and accumulated context properties (`TS2339: Property 'req' does not exist on type '{}'`).
  - Downstream middlewares and resolvers after `next({ ctx: maybeObj })` (where `maybeObj` is `T | undefined` or `T | null`) fail with `TS18048: 'ctx' is possibly 'undefined'` or `TS18047: 'ctx' is possibly 'null'`, even though runtime `ctx` is always a non-null object containing prior context keys.
  - Callers of `unstable_concat` combining required and optional object inputs are erroneously allowed to pass `undefined` at compile time, causing runtime `BAD_REQUEST` validation failures.

---

### 2. `Overwrite<any, TWith>` splits into a union that breaks property access for `any`-typed contexts and inputs

- **Priority:** High
- **File:** `packages/server/src/core/internals/utils.ts` (lines 11–30)
- **Evidence:**
  Previously, the outer conditional was `TType extends any ? ... : never`, which does not take the false branch when `TType` is `any`; `Overwrite<any, { user: string }>` resolved to `{ [x: string]: any; [x: number]: any; [x: symbol]: any }`.

  In the new implementation, `TType extends object` (line 11) is a distributive conditional type on the naked type parameter `TType`. In TypeScript, checking `any extends object` evaluates **both** branches and unions their results:
  - True branch: `{ [x: string]: any; [x: number]: any; [x: symbol]: any }`
  - False branch (lines 25–28): `TWith` (e.g., `{ user: string }`)
  - Result: `{ user: string } | { [x: string]: any; [x: number]: any; [x: symbol]: any }`.

  This flows through `CreateProcedureReturnInput` (`procedureBuilder.ts:38, 41, 44`), `ResolveOptions` (`utils.ts:70-72`), and `MiddlewareFunction` (`middleware.ts:135-137`). Verified with TypeScript 5.1.3 on `initTRPC.context<any>().create()` (which also arises from `initTRPC.context<typeof createContext>().create()` when `createContext` returns `any` / `Promise<any>`), as well as `t.procedure.input(z.any()).use(standaloneObjectMiddleware)`.
- **Failure / Breakage:**
  Adding any middleware that extends context (`next({ ctx: { user: 'alice' } })`) on an `any`-typed context breaks accessing any other property on `ctx` in downstream middlewares and resolvers with `TS2339: Property '...' does not exist on type '{ user: string; } | { [x: string]: any; [x: number]: any; [x: symbol]: any; }'. Property '...' does not exist on type '{ user: string; }'`. The same union degradation breaks arbitrary property access on `z.any()` inputs after object-typed standalone middlewares.

---

### 3. `extends object` guard still mangles non-plain object types (tuples, functions, classes with private/protected fields, `readonly` arrays, `Map`, `Set`, `Uint8Array`)

- **Priority:** Medium
- **File:** `packages/server/src/core/internals/utils.ts` (lines 11–20)
- **Evidence:**
  This PR introduces `TType extends object ? TWith extends object ? { [K in keyof TType | keyof TWith]: ... } : ...` specifically to avoid iterating over keys of non-object types when `CreateProcedureReturnInput` (`procedureBuilder.ts:41, 44`) applies `Overwrite<TPrev['_input_in'], TNext['_input_in']>` and `Overwrite<TPrev['_input_out'], TNext['_input_out']>` across middleware chains.

  However, in TypeScript, `object` includes all non-primitive types—tuples, arrays, functions, `Date`, `Map`, `Set`, `Uint8Array`, `RegExp`, and class instances—so all of them still enter the non-homomorphic mapped type on lines 14–20. Verified with TypeScript 5.1.3 using `.input(...).use((opts) => opts.next()).query(({ input }) => input)`:
  - **Tuples (`z.tuple([z.string(), z.number()])`):** `Overwrite<[string, number], [string, number]>` produces a mapped object `{ [x: number]: string | number; 0: string; 1: number; ... }` rather than a tuple. When serialized by `Serialize` (`packages/server/src/shared/internal/serialize.ts:30-31`), it misses the `T extends [unknown, ...unknown[]]` tuple branch and falls into `T extends readonly (infer U)[]`, degrading `inferRouterOutputs` from `[string, number]` to `(string | number)[]`.
  - **Functions (`z.function().args(z.string()).returns(z.number())`):** `keyof` omits call signatures, turning the inferred input and output types into `{}`.
  - **Classes with private/protected members (`z.instanceof(CustomClass)`):** `keyof` drops private/protected properties, producing a plain structural object missing the private field.
  - **`readonly` arrays (`readonly string[]`), `Map`, `Set`, `Uint8Array`:** The non-homomorphic mapped type strips `readonly` modifiers (e.g., `readonly string[]`, `Map.size`, `Set.size`, `Uint8Array.BYTES_PER_ELEMENT`) and expands the type into a mapped object of prototype methods, failing exact type equality checks (`expectTypeOf<Outputs['map']>().toEqualTypeOf<Map<string, number>>()` with `superjson`, `expectTypeOf<Outputs['readonlyArr']>().toEqualTypeOf<readonly string[]>()`, etc.).
- **Failure / Breakage:**
  Procedures with tuple, function, class instance, `readonly` array, `Map`, `Set`, or `Uint8Array` inputs followed by an inline middleware still suffer type corruption: tuple output types degrade to arrays of unions, function inputs become uncallable (`TS2349: This expression is not callable. Type '{}' has no call signatures`), class inputs become unassignable to their own class (`TS2741`), and `readonly` / built-in collection types lose their modifiers and identity.

---

### 4. `Overwrite<TType, never>` returns `never` instead of `TType`, contradicting its JSDoc and leaving unreachable dead branches

- **Priority:** Low
- **File:** `packages/server/src/core/internals/utils.ts` (lines 6–30)
- **Evidence:**
  The new JSDoc (lines 6–9) documents: "Otherwise it will overwrite the entire TType with TWith, unless TWith is never", line 22 comments "TWith is not an object but some non-never type, so fully overwrite TType", and line 29 writes `: TType` as the false branch of `TWith extends any`.

  Because `TWith` is a naked type parameter in distributive conditional types (`TWith extends object` on line 12 and `TWith extends any` on lines 21 and 26), instantiating `TWith = never` distributes over the empty union and short-circuits immediately to `never` without evaluating either branch. Verified with TypeScript 5.1.3: both `Overwrite<{ a: string }, never>` and `Overwrite<string, never>` resolve to `never` (not `{ a: string }` or `string`). Lines 24 (`: never`) and 29 (`: TType`) are unreachable dead code (and line 24 also contradicts the JSDoc by returning `never` rather than `TType`).
- **Failure / Breakage:**
  Any internal or external consumer of `@trpc/server/internals`'s exported `Overwrite<TType, TWith>` (`packages/server/src/internals.ts:11`) that relies on the documented contract that `TWith = never` leaves `TType` intact will unexpectedly receive `never`. Preserving `TType` for `TWith = never` requires a non-distributive `[TWith] extends [never]` check before distributing over `TWith`.
