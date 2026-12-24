# Thermo nuclear review: trpc/trpc#5017

Range reviewed: `2abb2d5cd19740be37272dac6ad7fdd36244ae54..7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`

The branch fixes the reported case: a plain `z.string()` input followed by a middleware now infers as `string`. Numbers, booleans, enums and optional inputs are fixed too. However, `Overwrite` is also the context-merging helper, and the new replacement rule breaks context and input types that work on `main`. Findings 1 to 3 are regressions from this branch. Findings 4 and 5 are cases of the targeted input bug that remain in the rewritten type.

## Findings

### 1. [High] Routers with an `any` context no longer compile once a middleware is involved

`packages/server/src/core/internals/utils.ts:11-30`. This is a regression from this branch.

The outer check changed from `TType extends any` to `TType extends object`. When `TType` is `any`, TypeScript evaluates such a conditional to the union of both branches. `Overwrite<any, { a: 1 }>` was `{ [x: string]: any; ... }` on `main`. On this branch it is `{ a: 1 } | { [x: string]: any; ... }`, because the new non-object branch adds a bare `TWith`. Context goes through the same helper (`procedureBuilder.ts:38`, `middleware.ts:65`, `middleware.ts:103`, `middleware.ts:136`, `utils.ts:71`), so any property missing from the bare `TWith` member becomes an error.

I compiled the same scratch file against the `main` and `review-head` sources with the repository's TypeScript 5.1.3. With `const t = initTRPC.context<any>().create()`:

- `t.middleware(({ ctx, next }) => { ctx.session; ... })` compiles on `main`. On the head it fails with "Property 'session' does not exist on type '{}'", because `deriveParamsFromConfig` sets `_ctx_out: {}` and the context becomes `{} | { [x: string]: any }`.
- `t.procedure.use(({ ctx, next }) => next({ ctx: { session: ctx.session } })).query(({ ctx }) => ctx.db)` compiles on `main`. On the head it fails with "Property 'db' does not exist on type '{ session: any; }'".
- `initTRPC.context<typeof createContext>()`, where `createContext` returns `Promise<any>`, fails in `t.middleware` the same way.

An application with an untyped context therefore stops type-checking on upgrade, including in the ordinary auth-middleware pattern, although nothing changed at runtime. The branch needs an explicit `any` case, or the context positions should keep the previous merge semantics.

### 2. [Medium] A middleware that passes a nullish or unknown `ctx` now erases the existing context type

`packages/server/src/core/internals/utils.ts:21-28`, applied to context at `packages/server/src/core/internals/procedureBuilder.ts:38`. This is a regression from this branch.

A non-object `TWith` now replaces `TType` entirely. That is right for a primitive input but wrong for context, which the runtime always merges: `callRecursive` computes `{ ...callOpts.ctx, ...nextOpts.ctx }` (`procedureBuilder.ts:371-374`), so spreading `undefined` or `null` keeps every existing key. On `main`, `Overwrite<{ a: 1 }, undefined>` and `Overwrite<{ a: 1 }, unknown>` were both `{ a: 1 }`, which matches the runtime. On this branch they are `undefined` and `unknown`.

With `initTRPC.context<{ a: string }>()`, each of these ends in `.query(({ ctx }) => ctx.a)`, compiles against `main`, and fails against the head:

- `.use((o) => o.next({ ctx: cond ? { user: 1 } : undefined }))` gives "'ctx' is possibly 'undefined'".
- `.use((o) => o.next({ ctx: user && { user } }))`, with a nullable `user`, gives "'ctx' is possibly 'null'".
- `.use(() => { throw new TRPCError({ code: 'FORBIDDEN' }) })` gives "Property 'a' does not exist on type '{}'". Nothing is inferred for `$Params`, so its `_ctx_out` falls back to `unknown`.
- `.use(anyMw)`, with a middleware typed `any`, fails with the same error for the same reason.

Valid middleware code breaks at compile time, and the new type claims `ctx` can be nullish when it cannot. `Overwrite` now serves two different operations, replacing an input and merging a context, and only the first should have changed.

### 3. [Medium] A middleware that tolerates `undefined` input makes a required procedure input optional for clients

`packages/server/src/core/internals/utils.ts:21-28`, applied to inputs at `packages/server/src/core/internals/procedureBuilder.ts:39-44`. This is a regression from this branch.

`TWith` is distributed, and its `undefined` member now survives as `undefined` instead of collapsing back to `TType`. When a standalone middleware declares a wider input than the procedure's parser, the wider type wins. For example:

`t.procedure.input(z.object({ id: z.string() })).use(experimental_standaloneMiddleware<{ input: { id: string } | undefined }>().create((o) => o.next())).query(({ input }) => input.id)`

On `main` the inferred client input is `{ id: string }`, and `client.proc.query()` is rejected with "Expected 1-2 arguments, but got 0". On the head the input is `void | { id: string } | undefined`, so `client.proc.query()` compiles. The middleware does not relax the runtime parser: Zod still rejects `undefined`, and the caller gets a `BAD_REQUEST` that the types used to prevent. The resolver also stops compiling, with "'input' is possibly 'undefined'", although a validated input is always present there.

The same happens for `z.string()` with a middleware input of `string | undefined`, and for `.input(z.object({ id: z.string() })).unstable_concat(t.procedure.input(z.object({ b: z.string() }).optional()))`. A middleware's declared input is a requirement the procedure must satisfy, so it should not widen what the parser already established.

### 4. [Medium] The rewritten object branch still turns optional input fields into required ones

`packages/server/src/core/internals/utils.ts:14-20`. This failure already exists on `main`. I report it because the branch rewrites this type specifically to fix input inference after a middleware, and this case remains broken.

The mapped type iterates over `keyof TType | keyof TWith`, which is not a homomorphic mapping, so it drops the `?` modifier. `Overwrite<{ a?: 1 }, { a?: 1 }>` evaluates to `{ a: 1 | undefined }`. `_input_in` passes through it whenever `.use()` follows `.input()`, even when the middleware only calls `next()`.

For `t.procedure.input(z.object({ a: z.string().optional(), b: z.number() })).use((o) => o.next()).query(...)`, the client input is inferred as `{ a: string | undefined; b: number }`. `client.proc.query({ b: 1 })` is rejected with "Property 'a' is missing", while the same procedure without the middleware accepts it. Fields with `.default()` are affected too: `z.object({ a: z.string().default('x') })` followed by the no-op middleware rejects `query({})`. Clients are forced to pass `a: undefined` explicitly for inputs the server accepts. The new regression test covers only `z.string()`, so it does not detect this.

### 5. [Low] Branded primitive inputs are still mangled because they satisfy `extends object`

`packages/server/src/core/internals/utils.ts:11-20`. On `main` this also fails; the new object check fixes plain primitives but misses this form of the same bug.

A Zod brand is `string & BRAND<'UserId'>`. The intersection includes an object type, so it passes `TType extends object` and `TWith extends object` and goes into the key-by-key branch, which iterates over the string prototype's keys. That is the behaviour the commit message says it removes.

For `const id = z.string().brand<'UserId'>()` and `t.procedure.input(id).use((o) => o.next()).query(({ input }) => input)`, `input` in the resolver is an object with `charAt`, `charCodeAt` and so on. Passing it to a function that takes `UserId` fails to compile. The inferred output is `{ [x: number]: string; length: number }`, so `const s: string = await client.proc.query('x')` fails as well. Without the middleware the resolver input and output keep the branded string type. Only a brand at the top level of the input is affected; a branded field inside an object input is preserved. Testing for primitives before testing for objects would cover it.

## Verification and limits

- `tsc --noEmit -p tsconfig.json` in `packages/tests` passes on the head, so the existing suite does not cover any of the findings.
- I type-checked identical scratch files against the server and client sources from `main` and from the head. Every quoted type and error comes from those runs.
- `tsc` in `packages/server` reports six errors, all inside the installed `next` package's declarations and none in `packages/server/src`.
- I did not run the vitest suite. Statements about runtime behaviour come from reading `createProcedureCaller` and `createInputMiddleware`.
- The change is type-only. I found no runtime security issue, feature-gate leak, or change to how developers build or run the repository.
- The new test defines `voidWithMiddleware` but never asserts on its inferred types.
