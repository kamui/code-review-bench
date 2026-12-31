# Review: trpc/trpc#5017 — fix(server): inference fix for inputs with middleware

**Verdict: Request changes.** The fix works for plain primitive inputs, but the same type also builds the middleware context, and two context patterns that compiled before now fail.

**Reviewed ref:** `review-head` at `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`, against merge-base `2abb2d5cd19740be37272dac6ad7fdd36244ae54`. The checkout was clean before and after the review.

## Findings

### 1. Required

**`packages/server/src/core/internals/utils.ts:21-23` — Regression: `next({ ctx: undefined })` now erases the context type.**

`Overwrite` also computes `_ctx_out` (`procedureBuilder.ts:38`, `middleware.ts:65`, `middleware.ts:103`) and the resolver's `ctx`. When a middleware's `ctx` can be `undefined` or `null`, the new branch replaces the whole context with that value. At runtime the context is spread, `{ ...callOpts.ctx, ...nextOpts.ctx }`, so the previous context is kept.

```ts
const t = initTRPC.context<{ req: string }>().create();
t.procedure
  .use(({ next }) => next({ ctx: cond ? { user: 'x' } : undefined }))
  .query(({ ctx }) => ctx.req);
// base: ctx is { req } | { user; req }            -> compiles
// head: ctx is { user; req } | undefined          -> TS18048 'ctx' is possibly 'undefined'
```

The base type was correct here. The head type is wrong and breaks code that compiled before. A plain `next({ ctx: undefined })` or `next({ ctx: null })` fails the same way.

Suggested fix: don't share one type between two merge rules. Keep the previous key-by-key `Overwrite` for contexts, since it matches the runtime spread. Apply "replace non-objects" only to `_input_in` and `_input_out` in `CreateProcedureReturnInput`, through a separate input-specific type.

### 2. Required

**`packages/server/src/core/internals/utils.ts:11` — Regression: an `any` context becomes a union that rejects its own properties.**

`any extends object` takes both branches of the conditional. `Overwrite<any, { user: string }>` is therefore now `{ [x: string]: any } | { user: string }`, where the old `TType extends any` check gave only the index-signature type.

```ts
const t = initTRPC.context<any>().create();
t.procedure
  .use(({ next }) => next({ ctx: { user: 'x' } }))
  .query(({ ctx }) => ctx.other);
// base: compiles
// head: TS2339 Property 'other' does not exist on type '{ user: string }'
```

This affects any project with an untyped (`any`) context as soon as one middleware extends it. Restoring the old type for contexts, as suggested above, fixes this too. If you keep a single type, `any` needs its own check before the `extends object` test.

### 3. Optional

**Consider (pre-existing, not a regression):** **`packages/server/src/core/internals/utils.ts:14-20` — Object-like inputs are still altered by a pass-through middleware.**

The PR fixes plain primitives, but anything that `extends object` still goes through the key-by-key mapping. The results are the same on base and head after `.use((opts) => opts.next())`:

- **Optional keys become required.** `z.object({ a: z.string().optional(), b: z.number() })` infers as `{ a: string | undefined; b: number }`, so a client sending `{ b: 1 }` gets TS2741. Without the middleware it compiles.
- **Branded primitives are still garbled.** A brand is an intersection with an object, so `z.string().brand('Id')` takes the object branch. The resolver's `input` is no longer assignable to `string`. This is the symptom the PR sets out to fix.
- **Classes with private members lose them.** The result of `z.instanceof(Foo)` is no longer assignable to `Foo`.

A pass-through middleware should leave the input type alone. One option is to skip the mapping when the previous input already satisfies the next one:

```ts
type OverwriteInput<TPrev, TNext> = [TPrev] extends [TNext]
  ? TPrev
  : Overwrite<TPrev, TNext>;
```

I checked this only as a standalone type. It returned the input unchanged for optional keys, brands, arrays, dates and unions. I did not run it inside the builder. If you leave this out of the PR, please file an issue for it, because the optional-key case affects ordinary schemas.

### 4. Optional

**Optional:** **`packages/tests/server/regression/issue-5020-inference-middleware.test.ts:21-40` — The test covers only the string-over-string case.**

The changed type has several branches and is shared with contexts, but only `Overwrite<string, string>` is asserted here. That is why the full type-check stays green with both context regressions above. Please add cases for:

- a middleware whose `ctx` may be `undefined`, followed by a read of an original context property
- an `any` context extended by a middleware

`voidWithMiddleware` is also declared at line 13 but never asserted. Either check its input type or remove it.

### 5. Nit

**Nit:** **`packages/server/src/core/internals/utils.ts:9` — The "unless TWith is never" comment is wrong, and the branches behind it are unreachable.**

The conditional distributes over `TWith`, so `never` short-circuits it: `Overwrite<{ a: 1 }, never>` and `Overwrite<string, never>` are both `never`, not `TType`. The `: never` at line 24, the `: TType` at line 29 and the `: never` at line 30 are never selected. This shorter form gave identical results for all 144 type pairs I compared, including `any`, `unknown`, `never`, unions and brands:

```ts
TType extends object
  ? TWith extends object
    ? { /* key-by-key */ }
    : TWith
  : TWith;
```

### 6. Nit

**Nit:** **PR description — The body is still the unfilled template.**

`Closes #` is blank, although the test file name points to issue 5020. Please link the issue and say why `Overwrite` changed. The message on commit `7dc04a7e9` already explains it well and could be reused.

## Five axes

- **Correctness:** Primitive inputs, including optional, nullable, enum and `string | number`, now infer correctly after a middleware. The two context regressions need fixing before merge.
- **Readability:** The type has unreachable branches and one incorrect comment.
- **Architecture:** One helper now serves two different merge rules. Contexts are spread, while non-object inputs are replaced. Separating them resolves both required findings.
- **Security:** No concerns. This is a type-only change with no runtime effect.
- **Performance:** No runtime impact. I did not measure type-checking cost.

## Verification

- **Type-check on head:** `tsc --noEmit -p tsconfig.json` in `packages/tests` passes.
- **Regression test:** The new test's `strWithMiddleware` assertions fail to type-check against the base source and pass on head, so the test does catch the original bug.
- **Base and head comparison:** I type-checked the same probe files against both versions of `packages/server/src`, from the private work directory. Every "regression" and "pre-existing" label above comes from that comparison.
- **Not run:** The skill's condition-inversion experiment, because the task does not explicitly permit testing a mutated copy. I also did not run the vitest suite or type-check the examples.

## Merge recommendation

**Request changes.** Fix the two context regressions and add tests for them. The remaining comments are optional.
