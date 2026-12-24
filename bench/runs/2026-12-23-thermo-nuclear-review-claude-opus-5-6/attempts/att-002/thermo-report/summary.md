# Thermo nuclear review: trpc/trpc#5017

Range: `2abb2d5cd19740be37272dac6ad7fdd36244ae54..7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`

The PR fixes the reported case: a plain `z.string()` input followed by a middleware now infers as `string`. However, `Overwrite` is shared by input and context inference, and the new "replace entirely" branch causes two type regressions compared with `main`. Two other input-with-middleware failures remain in the object branch.

## Findings

### 1. Middleware that passes a nullish `ctx` now erases the procedure's context type

**Priority: High (regression introduced by this PR).** `packages/server/src/core/internals/utils.ts:21-23`

`Overwrite` is also what computes `_ctx_out` (`procedureBuilder.ts:38`, `middleware.ts:65` and `:103`) and the resolver and middleware `ctx` (`utils.ts:71`, `middleware.ts:136`). Unlike `_input_in` and `_input_out`, the context path has no `UnsetMarker` guard. With the new non-object branch, any part of `TNext['_ctx_out']` that is `undefined`, `null` or `unknown` replaces the whole context. On `main`, those cases kept the keys of `TType`.

The new type contradicts the runtime. `createProcedureCaller` merges with `{ ...callOpts.ctx, ...nextOpts.ctx }` (`procedureBuilder.ts:373`), so `next({ ctx: undefined })` leaves the existing context intact.

I compiled the same probe against `main` and the head. With context `{ user: string }` and `session: { org: string } | undefined`:

- `t.procedure.use((o) => o.next({ ctx: session })).query(({ ctx }) => ctx.user)` compiles on `main`. On the head it fails with `TS18048: 'ctx' is possibly 'undefined'`. The same happens through `t.middleware(...)`, and inside a middleware chained with `unstable_pipe`. Using `null` gives the equivalent `TS18047`.
- `t.procedure.use(() => { throw new TRPCError({ code: 'FORBIDDEN' }) }).query(({ ctx }) => ctx.user)` compiles on `main`. On the head, `$Params` falls back to `_ctx_out: unknown`, `ctx` becomes `{}`, and it fails with `TS2339: Property 'user' does not exist on type '{}'`. `next({ ctx: value })` with `value: unknown` fails the same way.

**Impact:** existing user code that conditionally adds context stops compiling on upgrade, and the reported "possibly undefined" can never occur at runtime. The replace-entirely rule is right for inputs but wrong for context, which needs merge semantics that ignore non-object values.

### 2. A middleware that accepts optional input makes a required procedure input optional

**Priority: High (regression introduced by this PR).** `packages/server/src/core/internals/utils.ts:21-23`

`Overwrite` distributes over `TWith`. When a reusable middleware declares a wider input than the procedure, such as `{ id?: string } | undefined`, the `undefined` member now takes the new `TWith` branch and is added to the result. `CreateProcedureReturnInput` (`procedureBuilder.ts:39-44`) applies this to both `_input_in` and `_input_out`. On `main`, the `undefined` member contributed only the procedure's own object keys, so the input stayed required.

Reproduction, compiled against both revisions:

```ts
const mwOpt = experimental_standaloneMiddleware<{
  input: { id?: string } | undefined;
}>().create((o) => o.next());

t.procedure
  .input(z.object({ id: z.string(), b: z.number() }))
  .use(mwOpt)
  .query(({ input }) => input.b);
```

- `main`: the resolver compiles, and `caller.mwOpt()` is rejected with `TS2554: Expected 1 arguments, but got 0`.
- Head: the resolver fails with `TS18048: 'input' is possibly 'undefined'`, and `caller.mwOpt()` type-checks.

`ProcedureArgs` (`procedure.ts:65-70`) makes the argument optional whenever `undefined extends _input_in`, so the error reaches clients. `{ id: string } | null` similarly makes `null` a valid client input. `string | { id: string }` makes any string valid.

**Impact:** the middleware only observes the input and the Zod parser still requires the object. Clients therefore lose the compile-time error and get a runtime `BAD_REQUEST`, while correct resolvers stop compiling. `unstable_concat` with a procedure whose object input is `.optional()` also newly fails in the resolver with `TS18048`.

### 3. Optional input keys are still turned into required keys after any middleware

**Priority: Medium (already broken on `main`; this PR's fix leaves it in place).** `packages/server/src/core/internals/utils.ts:14-20`

The object branch keeps the mapped type `[K in keyof TType | keyof TWith]`. Mapping over that union is not homomorphic, so the `?` modifiers are dropped. Even a pass-through middleware evaluates `Overwrite<X, X>` for the input, so `{ cursor?: string }` becomes `{ cursor: string | undefined }`.

I checked this on the head with a control:

- `t.procedure.input(z.object({ cursor: z.string().optional() })).query(...)`, called with `({})`, compiles.
- The same procedure with `.use((o) => o.next())` after `.input(...)`, called with `({})`, fails with `TS2345: Argument of type '{}' is not assignable to parameter of type '{ cursor: string | undefined; }'`.

**Impact:** adding a no-op middleware after `.input()` forces every client to pass each optional key explicitly. This is the input-with-middleware inference failure the PR title says it fixes, for a very common input shape. The new regression test covers only `z.string()`, so it does not expose the gap.

### 4. Branded strings and class instances are still mangled because they match `extends object`

**Priority: Medium (already broken on `main`; this PR's fix is incomplete).** `packages/server/src/core/internals/utils.ts:11-20`

The new test for "object" is `extends object`. A branded primitive such as `string & z.BRAND<'UserId'>` satisfies it through its brand member, so it still goes through the key-by-key mapping. That produces the `charCodeAt`-style object type the last commit says it removes. Class instances also take this branch and lose their private members.

Checked on the head:

- `t.procedure.input(z.string().brand<'UserId'>()).use((o) => o.next()).query(({ input }) => { const id: UserId = input; })`, where `UserId` is the schema's output type, fails with `TS2322: Type '{ [x: number]: string; ... charAt: ...; charCodeAt: ... }' is not assignable`. Assigning `input` to a plain `string` fails too. Without the middleware, the branded assignment compiles.
- `z.instanceof(Priv)`, where `Priv` has a private field, followed by the same middleware yields `{ y: number }`. That is not assignable to `Priv` (`Property 'x' is missing`).
- Arrays and tuples are also rebuilt as mapped objects rather than kept as `string[]` or `[string, number]`. In my probes they remained assignable to the original type, so the effect there is an unreadable, non-identical inferred type.

**Impact:** a resolver cannot pass a validated branded ID to a function that expects that ID, or even one that expects a string, once any middleware follows `.input()`. The fix works for plain primitives only.

## What I checked

- I traced every use of `Overwrite` in `packages/`: `procedureBuilder.ts`, `middleware.ts`, `ResolveOptions` in `utils.ts`, and the type re-export in `internals.ts`.
- `tsc --noEmit -p packages/tests/tsconfig.json` passes on the head, including the new test. The existing suite does not cover any of the findings above.
- I compiled identical scratch probes against `main` and the head with the clone's TypeScript 5.1.3. All type results quoted above come from those runs. The scratch configuration also reported missing Node global types inside the server sources on both revisions; those errors are unrelated.
- I did not run the vitest suite. The runtime statements come from reading `createProcedureCaller` and `createInputMiddleware`.
- The PR changes types and tests only. I found no security issue, feature-gate leak, or change to how developers run or build the repository.

Non-blocking note: the doc comment says `TWith` replaces `TType` "unless TWith is never". In fact `Overwrite<X, never>` is `never`, as it was on `main`, because the conditional distributes over `TWith`. The `: TType` fallback on line 29 is therefore unreachable.
