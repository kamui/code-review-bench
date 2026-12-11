# Thermo Nuclear Review — `trpc/trpc#5017`

Scope audited: `2abb2d5cd19740be37272dac6ad7fdd36244ae54..7dc04a7e94654dfad6ef1289dfe01a0a206fff3b` (`main...review-head`), covering changes in `packages/server/src/core/internals/utils.ts` and `packages/tests/server/regression/issue-5020-inference-middleware.test.ts`.

All findings below were verified against the repository's TypeScript compiler (`packages/tests/node_modules/.bin/tsc`) comparing the `main` and `review-head` definitions of `Overwrite`.

---

## Finding 1 — `Overwrite<TObj, TWith>` wipes out or nullifies object types when `TWith` is `unknown`, `undefined`, `null`, `void`, or a union containing them

**Priority:** High
**File:** `packages/server/src/core/internals/utils.ts`, lines 11–24

**Evidence traced:**
On `main`, `Overwrite<TType, TWith>` always mapped over `keyof TType | keyof TWith`. Because `keyof unknown`, `keyof undefined`, `keyof null`, and `keyof void` all evaluate to `never`, overwriting an object type with any of those types preserved `TType` unchanged (and `Overwrite<{ a: string }, { b: number } | undefined>` evaluated to `{ a: string } | { a: string; b: number }`).

In `packages/server/src/core/internals/utils.ts:11-24`, when `TType extends object` is true and `TWith extends object` is false, the branch `: TWith extends any ? TWith : never` now replaces the entire `TType` object with `TWith`:
- `Overwrite<{ user: string }, unknown>` changed from `{ user: string }` to `unknown`.
- `Overwrite<{ user: string }, undefined>` changed from `{ user: string }` to `undefined`.
- `Overwrite<{ user: string }, null>` changed from `{ user: string }` to `null`.
- `Overwrite<{ user: string }, { extra: number } | undefined>` changed from `{ user: string } | { user: string; extra: number }` to `{ user: string; extra: number } | undefined`.

**Failure / breakage caused:**
Because `Overwrite` is used across tRPC to merge middleware contexts (`packages/server/src/core/internals/procedureBuilder.ts:38`, `packages/server/src/core/middleware.ts:65, 103, 136`, `packages/server/src/core/internals/utils.ts:71`) and procedure/middleware inputs (`packages/server/src/core/internals/procedureBuilder.ts:39-44`), this introduces three breaking regressions relative to `main`:

1. **Unconditionally throwing middlewares or `unknown` context outputs wipe out all `ctx` properties:** When a middleware throws unconditionally (e.g., `t.middleware(() => { throw new TRPCError({ code: 'UNAUTHORIZED' }); })`, inline `.use(() => { throw ...; })`, or `.unstable_pipe(() => { throw ...; })`), TypeScript cannot infer `$Params` from the `never` return type and falls back to the constraint `ProcedureParams` (`packages/server/src/core/procedure.ts:28`), whose `_ctx_out` defaults to `unknown`. `CreateProcedureReturnInput` then evaluates `Overwrite<RootCtx, unknown>` -> `unknown`, and `ResolveOptions` (`packages/server/src/core/internals/utils.ts:70-72`) applies `Simplify<unknown>` -> `{}`. Every property on `ctx` vanishes in downstream resolvers (`error TS2339: Property 'user' does not exist on type '{}'`). The same failure occurs if a middleware passes an `unknown` value to `next({ ctx })`.
2. **Optional/nullable `ctx` passed to `next({ ctx })` produces a false `undefined`/`null` context type that contradicts runtime behavior:** At runtime (`packages/server/src/core/internals/procedureBuilder.ts:371-374`), tRPC merges context via object spread `{ ...callOpts.ctx, ...nextOpts.ctx }`, which is a no-op for `undefined`/`null` and always preserves `callOpts.ctx`. Previously, `next({ ctx: maybeExtra })` where `maybeExtra: { extra: number } | undefined` produced `RootCtx | (RootCtx & { extra: number })`. It now produces `(RootCtx & { extra: number }) | undefined` (and `next({ ctx: undefined })` produces `undefined`), breaking downstream middlewares and resolvers with `error TS18048: 'ctx' is possibly 'undefined'`.
3. **Required object procedure inputs falsely become optional/nullable (`| undefined` / `| null`) when combined with standalone middlewares or `unstable_concat`:**
   - When a procedure with `.input(z.object({ a: z.string(), b: z.number() }))` attaches `experimental_standaloneMiddleware<{ input: { a: string } | undefined }>()` (or `| null`), `CreateProcedureReturnInput` (`packages/server/src/core/internals/procedureBuilder.ts:39-44`) evaluates `Overwrite<{ a: string; b: number }, { a: string } | undefined>`. On `main` this remained `{ a: string; b: number }`; now it becomes `{ a: string; b: number } | undefined`. This breaks server resolvers (`error TS18048: 'input' is possibly 'undefined'`) and causes `ProcedureArgs` (`packages/server/src/core/procedure.ts:68`) and `inferRouterInputs` to treat the required input as optional (`void | { a: string; b: number } | undefined`), letting clients omit the argument at compile time and fail Zod validation at runtime.
   - The same regression affects `proc1.unstable_concat(proc2)` when `proc1` has a required object input (`z.object({ a: z.string() })`) and `proc2` has an optional object input (`z.object({ b: z.number() }).optional()`): `Overwrite<{ a: string }, { b: number } | undefined>` degrades from `{ a: string } | { a: string; b: number }` to `{ a: string; b: number } | undefined`, falsely making the client input optional.

---

## Finding 2 — Distributing `TType extends object` over `any` breaks `initTRPC.context<any>()` after middlewares that extend `ctx`

**Priority:** Medium
**File:** `packages/server/src/core/internals/utils.ts`, lines 11–30

**Evidence traced:**
On `main`, `Overwrite<any, { a: number }>` only checked `TType extends any`, so it did not split `any` across true and false branches; it resolved to `{ [x: string]: any; [x: number]: any; [x: symbol]: any }`.

In `packages/server/src/core/internals/utils.ts:11`, `TType extends object` is a distributive conditional type on naked type parameter `TType`. When `TType` is `any`, TypeScript evaluates both branches and unions them:
- True branch (`any extends object`, lines 12–20): `{ [x: string]: any; [x: number]: any; [x: symbol]: any }`
- False branch (`!(any extends object)`, lines 25–29): `TWith` (`{ a: number }`)
- Combined result: `{ a: number } | { [x: string]: any; [x: number]: any; [x: symbol]: any }`

**Failure / breakage caused:**
Any router initialized with `initTRPC.context<any>().create()` that uses a middleware returning `next({ ctx: { a: 1 } })` (going through `procedureBuilder.ts:38` and `utils.ts:71`) now fails compilation whenever a downstream middleware or resolver accesses any context property not in `{ a: number }` (e.g., `ctx.anything`): `error TS2339: Property 'anything' does not exist on type '{ a: number; } | { [x: string]: any; [x: number]: any; [x: symbol]: any; }'. Property 'anything' does not exist on type '{ a: number; }'`. On `main`, this compiled cleanly.

---

## Finding 3 — Gating key-by-key mapping on `extends object` still mangles branded primitives, tuples, arrays, functions, and classes with private fields

**Priority:** Medium
**File:** `packages/server/src/core/internals/utils.ts`, lines 11–20

**Evidence traced:**
The PR modifies `Overwrite` to prevent iterating keys of non-object types (so `.input(z.string()).use((opts) => opts.next())` no longer turns `string` into `{ charAt: ..., charCodeAt: ... }`) by guarding the mapped type with `TType extends object ? TWith extends object ? { [K in keyof TType | keyof TWith]: ... }`.

In TypeScript, `object` matches all non-primitive types, not only plain key-value records. Because inline `.use((opts) => opts.next())` evaluates `Overwrite<T, T>` on `_input_in` and `_input_out` (`packages/server/src/core/internals/procedureBuilder.ts:41, 44`), every non-plain type satisfying `extends object` still enters the non-homomorphic mapped-type branch:
- **Branded primitives (`z.string().brand<'UserId'>()`, `z.number().brand<'Port'>()`):** Intersecting a primitive with a brand object satisfies `extends object`, so `Overwrite<string & z.BRAND<'UserId'>, string & z.BRAND<'UserId'>>` still produces `{ [x: number]: string; charAt: ...; charCodeAt: ...; [BRAND]: ... }` — the exact bug this PR targets.
- **Tuples (`z.tuple([z.string(), z.number()])`):** `[string, number] extends object` is true; `Overwrite` produces a non-homomorphic 35-property mapped object (`{ [x: number]: string | number; [iterator]: ...; 0: string; ... }`) rather than `[string, number]`.
- **Arrays (`z.array(z.string())`):** `string[] extends object` is true; `Overwrite` produces a 35-property mapped object (`{ [x: number]: string; [iterator]: ...; flat: ... }`) rather than `string[]`.
- **Functions (`z.function()`):** Functions satisfy `extends object` and have no own keys, so `Overwrite` collapses the function type to `{}`.
- **Classes with `private`/`protected` members (`z.instanceof(MyClass)` or `initTRPC.context<MyClass>()`):** `keyof` omits private/protected fields, stripping them from the resulting type.

**Failure / breakage caused:**
Verified with `tsc` on `.input(schema).use((opts) => opts.next()).query(({ input }) => input)`:
- Branded string/number inputs are not even assignable to `string`/`number` or the branded type inside resolvers (`TS2345`), and `Serialize` (`packages/server/src/shared/internal/serialize.ts:32`) turns client outputs into `{ [x: number]: string; length: number }` for branded strings and `{}` for branded numbers (`TS2322`).
- Tuple inputs expose a mangled 35-property object in `inferRouterInputs`, and `Serialize` (`packages/server/src/shared/internal/serialize.ts:30`) fails the tuple check `T extends [unknown, ...unknown[]]`, degrading `inferRouterOutputs` / client return types from `[string, number]` to `(string | number)[]` (`TS2322`).
- Array inputs expose a mangled 35-property object in `inferRouterInputs` instead of `string[]`.
- Function inputs lose their call signature and fail to invoke (`TS2349: This expression is not callable. Type '{}' has no call signatures.`).
- Class inputs/contexts with private members lose assignability to the class (`TS2741: Property '...' is missing`).

---

## Finding 4 — `Overwrite<TType, never>` evaluates to `never` instead of `TType`, contradicting its JSDoc contract and leaving unreachable dead code

**Priority:** Low
**File:** `packages/server/src/core/internals/utils.ts`, lines 4–30

**Evidence traced:**
The new JSDoc (lines 6–9) states:
> `Otherwise it will overwrite the entire TType with TWith, unless TWith is never.`

And line 29 writes `: TType` as the false branch of `TWith extends any` (line 26). However, because `TWith` is a naked type parameter in distributive conditional types (`TWith extends object` on line 12 and `TWith extends any` on line 26), instantiating `TWith = never` distributes over the empty union and immediately short-circuits the entire conditional to `never`. Additionally, line 24 (the `TType extends object` branch) returns `never` rather than `TType`, and line 29 (`: TType`) is completely unreachable dead code (`TWith extends any` is true for every non-`never` type and distributes to `never` for `never`).

**Failure / breakage caused:**
Verified with `tsc`: both `Overwrite<{ a: string }, never>` and `Overwrite<string, never>` evaluate to `never` instead of preserving `TType`. Since `Overwrite` is exported via `packages/server/src/internals.ts:11` and used for context/input composition, any call site or consumer passing `TWith = never` relying on the documented contract silently gets `never` rather than `TType`. Guarding against `never` requires a non-distributive tuple check (`[TWith] extends [never] ? TType : ...`).
