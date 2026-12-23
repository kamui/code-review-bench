# Thermo-nuclear review: trpc/trpc#5017 (`2abb2d5c..7dc04a7e`)

The change rewrites the `Overwrite` type and adds one regression test. It fixes what it sets out to fix for plain primitive and optional inputs. It also changes how the context is typed, and two of those changes stop code that compiled on the base from compiling. A third case the fix does not reach is listed last. Nothing here changes runtime behaviour, and I found no security, devex or feature-gate problem.

## Findings

### 1. [P2] A nullable or `unknown` context extension now erases or nullifies `ctx`

`packages/server/src/core/internals/utils.ts:21-24`

When `TType` is an object and `TWith` is not, the new branch returns `TWith` in place of the whole of `TType`. `Overwrite` also builds the context (`procedureBuilder.ts:38`, `middleware.ts:103`, `utils.ts:70-72`, `middleware.ts:135-137`), and `next<$Context>({ ctx })` accepts any type for `$Context`. At runtime the context is merged, not replaced: `{ ...callOpts.ctx, ...nextOpts.ctx }` (`procedureBuilder.ts:372-373`), so spreading `undefined` or `null` keeps the old context. The types now say the opposite.

With a `{ a: string }` context, each of these compiles on the base and fails on the head:

- `.use((o) => o.next({ ctx: loadExtra() }))`, where `loadExtra(): { u: number } | undefined`, then reading `ctx.a` in the resolver gives `TS18048: 'ctx' is possibly 'undefined'`.
- `o.next({ ctx: cond ? { u: 1 } : null })` then `ctx.a` gives `TS18047: 'ctx' is possibly 'null'`.
- The same nullable extension through a reusable `t.middleware(...)` gives `TS18048`.
- `o.next({ ctx: value })` with `value: unknown` makes `ctx` become `{}`, so `ctx.a` no longer type-checks.

The base mapped type iterated `keyof undefined` (no keys) for the nullish member and so preserved `ctx.a`. Replacing a primitive with `TWith` is deliberate for inputs, according to the commit message, but it is wrong for the context. A nullish or `unknown` `TWith` needs to leave an object `TType` in place, or the context needs its own merge type.

### 2. [P2] With `context<any>()`, reading context properties in middleware no longer compiles

`packages/server/src/core/internals/utils.ts:11-30`

`TType` is a naked type parameter, so `any extends object` takes both branches of the outer conditional. The result is a union of the key-by-key mapped type and bare `TWith`. TypeScript only allows a property read if every member of the union has the property, and the bare `TWith` member does not.

With `const t = initTRPC.context<any>().create()`, both of these compile on the base and fail on the head:

- `t.middleware((o) => { o.ctx.other; return o.next(); })` gives `TS2339: Property 'other' does not exist on type '{} | { [x: string]: any; ... }'`. `TWith` is the `{}` that `deriveParamsFromConfig` sets for `_ctx_out`, so this affects every `t.middleware` that reads a property of an `any` context.
- `t.procedure.use((o) => o.next({ ctx: { u: 1 } })).query(({ ctx }) => ctx.other)` gives `TS2339` on `'{ u: number; } | { [x: string]: any; ... }'`.

The same applies to any context type that resolves to `any`. The old type produced only index-signature object types here, so property reads stayed `any`. Handling an `any` `TType` explicitly before the `extends object` split would avoid the union.

### 3. [P3] Branded primitive inputs are still mangled inside the resolver after a middleware

`packages/server/src/core/internals/utils.ts:11-12`

This is not a regression: the base fails the same way. It is a case the new "only overwrite keys of objects" rule misses. A branded primitive such as `string & z.BRAND<'Id'>` satisfies `extends object`, so it still goes through the key-by-key mapped type.

`t.procedure.input(z.string().brand<'Id'>()).use((o) => o.next()).query(({ input }) => { const s: string = input; })` fails on the head with `TS2322`, because `input` is an object type listing `charAt`, `charCodeAt` and the other `String` members. The same line without `.use()` compiles. The client-side input type is fixed by this PR, since `_input_in` is a plain `string`. Only the resolver's `_input_out` is still affected.

## How this was checked

I compiled small probe files with the clone's `tsc` against two copies of `packages/server/src`, one at head and one with the base `utils.ts`, all under the work directory.

- `packages/tests` type-checks cleanly at head.
- The new test discriminates: it fails on the base `utils.ts` (lines 36-37) and passes on head.
- Optional object and optional string inputs through a middleware are mangled on the base and correct on head.
- The vitest runtime suite was not run.

Minor, not counted as a finding: the doc comment says `TType` is overwritten "unless TWith is never". In fact `Overwrite<X, never>` distributes to `never`, so the `: TType` branch at `utils.ts:29` is never reached. The base also gave `never`.
