# Review: fix(server): inference fix for inputs with middleware (trpc/trpc#5017)

**Verdict: Request changes.** The fix works for primitive inputs, but the shared type it changes also computes `ctx`, and some valid context code that compiles on `main` no longer does.

**Reviewed ref:** `review-head` at `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`, against `main` at `2abb2d5cd19740be37272dac6ad7fdd36244ae54`. The checkout was clean and on this ref before the checks ran.

## Context

Calling `.use()` after `.input(z.string())` turned the inferred input into an object listing every string method. The cause was `Overwrite<string, string>` mapping over the keys of `string`. The PR limits key-by-key merging to pairs of objects and otherwise lets the second type replace the first. String, number, boolean, enum, optional-string and transformed inputs now infer correctly.

## Findings

### 1. Required

**`packages/server/src/core/internals/utils.ts:11-30`: the new `Overwrite` breaks `ctx` inference (regression).**

`Overwrite` is not only used for inputs. It also computes `ctx` in `procedureBuilder.ts:38`, `middleware.ts:65`, `middleware.ts:103`, `middleware.ts:136` and `ResolveOptions` in this file. "A non-object `TWith` replaces `TType`" is right for inputs but wrong for context. At runtime, context is always merged with `{ ...callOpts.ctx, ...nextOpts.ctx }` (`procedureBuilder.ts:373`), so passing `undefined` or `false` keeps the existing context.

These all compile on `main` and fail on `review-head`:

```ts
// context: { user: string | null; req: number }
t.procedure
  .use((o) => o.next({ ctx: flag ? { a: 1 } : undefined }))
  .query(({ ctx }) => ctx.user); // TS18048: 'ctx' is possibly 'undefined'

t.procedure
  .use((o) => o.next({ ctx: flag && { a: 1 } }))
  .query(({ ctx }) => ctx.user); // TS2339: not on type 'false | {...}'

// initTRPC.context<any>()
t.procedure
  .use((o) => o.next({ ctx: { a: 1 } }))
  .query(({ ctx }) => ctx.whatever); // TS2339: not on type '{ a: number } | {...}'
```

`next({ ctx: undefined })` and a `ctx` typed `unknown` fail the same way. In the `any` case, `any extends object` takes both branches, so the result gains a bare `{ a: number }` member. The new types are wrong as well as stricter: `ctx` is never `undefined` or `false` in these handlers.

Suggested fix: leave `Overwrite` as it was for `ctx`, and give the two input fields in `CreateProcedureReturnInput` their own helper:

```ts
export type OverwriteInput<TPrev, TNext> = [TPrev, TNext] extends [TNext, TPrev]
  ? TPrev // the middleware did not change the input
  : TNext extends any
  ? TPrev extends object
    ? TNext extends object
      ? Overwrite<TPrev, TNext>
      : TNext
    : TNext
  : never;
```

I type-checked this in a scratch copy. The `ctx` cases above compile again, the new regression test passes, and the existing test files give the same type-check output as the PR head. Please add type tests for the conditional-`ctx` and `context<any>()` cases.

### 2. Optional

**Optional (pre-existing, not a regression):** `packages/server/src/core/internals/utils.ts:12-20`: **the same bug still affects object-like inputs.**

An inline `.use((opts) => opts.next())` leaves the input unchanged, yet the type is still rebuilt key by key whenever it extends `object`. These fail on both `main` and `review-head`:

- **Optional keys become required.** With `z.object({ a: z.string(), b: z.string().optional() })`, `caller.opt({ a: 'x' })` fails with "Property 'b' is missing". The same procedure without the middleware compiles.
- **Branded strings are still mangled.** With `z.string().brand<'Id'>()`, the resolver's `input` is no longer assignable to `string`, because `string & BRAND` extends `object`.
- **Known keys are lost next to an index signature.** With `z.object({ id: z.string() }).catchall(z.unknown())`, `input.id` becomes `unknown`.
- **Arrays, tuples and dates** still show the expanded method listing on hover, and unions of objects gain cross-merged members. I found no compile error from valid use of these.

The optional-key case is probably the most common and fits this PR's title. The identity check in the `OverwriteInput` sketch above fixes all of the listed failures. If you leave them out of this PR, please file a follow-up issue.

### 3. Optional

**Optional:** `packages/server/src/core/internals/utils.ts:8-9` and `21-30`: **the `never` comment does not match the behaviour, and the `: TType` branch is unreachable.**

The comment says `TWith` replaces `TType` "unless TWith is never", which reads as "`TType` is kept". In fact `Overwrite<{ a: 1 }, never>` and `Overwrite<string, never>` are both `never`, because a distributive conditional over `never` gives `never`. `TWith extends any` is true for everything else, so `: TType` on line 29 can never be selected. If you keep one type, a single `TWith extends any ?` wrapper around the two `extends object` checks would replace the duplicated branches. Please also correct the comment.

### 4. Optional

**Optional:** `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13-17`: **`voidWithMiddleware` is defined but never asserted, and only plain strings are covered.**

Add an assertion for `AppRouterInputs['voidWithMiddleware']`, or remove the procedure. The type now also has separate paths for non-object inputs, unions and mixed object/non-object pairs, so cases such as `z.string().optional()`, `z.object({...}).optional()` and an object with an optional key would be worth adding.

### 5. Nit

**Nit:** PR description: **the body is still the unfilled template** ("Closes #", with no summary of the change). The test file refers to issue 5020, but the PR does not link it. The message on `7dc04a7e9` already explains the cause well and could be reused, with a note that `Overwrite` also drives `ctx`.

## Five axes

- **Correctness:** The reported bug is fixed, but context inference regresses (finding 1). Object-like inputs keep the older form of the bug (finding 2).
- **Readability:** The nested conditionals repeat a branch, include an unreachable one, and carry a misleading comment (finding 3).
- **Architecture:** Inputs and context follow different runtime rules: a non-object input replaces the previous one, while context is always spread. One shared type cannot model both, so separate helpers are the better fit.
- **Security:** No concerns. The source change is types only.
- **Performance:** No runtime effect. I did not measure type-checking cost.

## Verification

- **Type-check at the head:** `tsc --noEmit -p tsconfig.json` in `packages/tests` passes (TypeScript 5.1.3).
- **Regression test:** it fails to type-check against the `main` sources, on both `strWithMiddleware` assertions, and passes against the head. It does catch the original bug.
- **Findings 1 to 3:** I reproduced each by compiling the same scratch file against exported `main` and `review-head` sources.
- **Suggested helper:** checked in a scratch copy only. That setup reports 12 unrelated errors, mostly from adapter dependencies it cannot resolve, and they are identical for the head and the suggested version.
- **Not run:** the Vitest runtime suite, the package build and lint. The new assertions are type-level, so `tsc` is the check that matters for them.
- **Condition inversion experiment:** not performed, because the task does not explicitly permit testing a mutated copy. The comparison with `main` shows that the test catches a full revert, not that each new branch is covered.

## Recommendation

- [ ] Approve
- [x] **Request changes:** fix finding 1 before merging. The other findings are optional.
