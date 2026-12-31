# Code review: `trpc/trpc#5017`, `main...review-head`

Fixed point: `main` (`2abb2d5c`); head `7dc04a7e`, 8 commits. There is no originating issue and the PR body is an unfilled template, so the Spec axis used the PR title and the message of commit `7dc04a7e`.

## Standards

The change touches two files: `packages/server/src/core/internals/utils.ts` and a new test, `packages/tests/server/regression/issue-5020-inference-middleware.test.ts`. This was a reading review only.

### (a) Documented-standard violations (hard)

None found.
- The new test is in `packages/tests`, as `CONTRIBUTING.md` ("Testing") describes, and follows the `issue-<n>-*.test.ts` naming that `.eslintrc.js` allows.
- The PR template asks for tests related to the change, and a regression test was added.
- The type parameter names are left to ESLint.

### (b) Baseline smells and readability (all judgement calls)

**S1. Possible Duplicated Code, plus redundant conditionals: `utils.ts` lines 21–30** (judgement call)

```ts
    : TWith extends any
    ? // TWith is not an object but some non-never type, so fully overwrite TType
      TWith
    : never
  : TType extends any
  ? TWith extends any
    ? // Same as above: just overwrite TType with TWith
      TWith
    : TType
  : never;
```

- **Why it matters:** the "replace `TType` with `TWith`" rule is written twice, and the second comment says so ("Same as above"). The `extends any` wrappers add nesting without changing the result. The `: TType` fallback on line 29 can't produce `TType`, so it suggests a behaviour that doesn't exist.
- **Suggested fix:** the following keeps `TType extends object` outermost, which preserves how unions and `never` distribute. This is by reasoning only, so confirm it with a type-check.
  ```ts
  export type Overwrite<TType, TWith> = TType extends object
    ? TWith extends object
      ? { /* key-by-key mapping */ }
      : TWith
    : TWith;
  ```

**S2. Misleading doc comment: `utils.ts` lines 8–9** (judgement call)

> "Otherwise it will overwrite the entire TType with TWith, unless TWith is never."

- **Why it matters:** this reads as "if `TWith` is `never`, `TType` is kept". But `TWith = never` distributes to `never` in both branches, so `TType` is not kept.
- **Suggested fix:** say "if `TWith` is `never`, the result is `never`". If keeping `TType` was the intent, the code needs a `[TWith] extends [never]` check instead.

**S3. Possible Speculative Generality (unused fixture): `issue-5020-inference-middleware.test.ts` lines 13–17** (judgement call)

```ts
  voidWithMiddleware: t.procedure
    .use((opts) => opts.next())
    .query(() => {
      // ..
    }),
```

- **Why it matters:** no assertion reads `voidWithMiddleware`, so it looks like the no-input case is tested when it isn't. That case is a useful one to cover next to a change to `Overwrite`.
- **Suggested fix:** assert its input and output types (`AppRouterInputs['voidWithMiddleware']` and `AppRouterOutputs['voidWithMiddleware']`), or delete the procedure.

No other baseline smells were found. The `// ^?` markers in the test match a convention used in other test files.

## Spec

The headline case is fixed, but `Overwrite` also types `ctx`, where the change introduces new regressions.

**What was checked with tsc 5.1.3**
- `packages/tests` type-checks with no errors at head.
- With the old `Overwrite` swapped into a scratch copy of `server/src`, the new test fails (TS2554 at test lines 36–37). So it does guard the string case, but only under `tsc`, since `expectTypeOf` checks nothing at runtime.
- "Old" and "new" results below come from the same probes run against both definitions.

### (b) Behaviour that wasn't asked for

The spec is scoped to inputs: *"inference fix for inputs with middleware"*. `Overwrite` is also used for `ctx` (`procedureBuilder.ts:38`, `middleware.ts:65, 103, 136`, `utils.ts` `ResolveOptions`), so `ctx` behaviour changed too. Findings P1–P3 are all new in this change and are in `packages/server/src/core/internals/utils.ts`.

**P1. High: a nullish `ctx` override now wipes the context type (lines 21–23).**
- Spec: *"a non-never TWith type will entirely replace TType"*
- With root ctx `{db: string}`:

| Middleware call | Old `ctx` | New `ctx` |
|---|---|---|
| `next({ctx: cond ? {user: 1} : undefined})` | `{db} \| {db; user}` | `{db; user} \| undefined` |
| `next({ctx: null})` | `{db}` | `null` |

- The first case makes `ctx.db` fail with TS18048, "'ctx' is possibly 'undefined'". It happens with both inline `.use` and `t.middleware`.
- At runtime, `{...callOpts.ctx, ...nextOpts.ctx}` keeps `db`, so the new types are wrong.
- Verified with tsc.

**P2. Medium: an `unknown` override drops the existing context (lines 21–23).**
- Spec: *"only overwrite keys of objects"*
- `next({ctx: x as unknown})` with root `{db: string}` gave `{db: string}` before and gives `{}` now.
- Verified with tsc.

**P3. Medium: an `any` context becomes a union (lines 11–30).**
- Spec: *"keys are only iterated and overwritten in the case of objects"*
- `any` distributes into both branches of `TType extends object`.
- With `initTRPC.context<any>()`, `next({ctx: {u: 1}})` then gives `{u: number} | {[x]: any} | {[x]: any}`. `ctx.foo` now fails with TS2339; it compiled before.
- Verified with tsc.

**Suggested fix for P1–P3 (not verified):** either keep the old mapped type for `ctx` and use a separate type for inputs, or add explicit guards:
- keep an object `TType` when `TWith` is `null`, `undefined` or `unknown`;
- detect `any` (`0 extends 1 & TType`) and send it down the key-merge path.

Add `ctx` regression tests for each case.

### (c) Implemented, but wrong

**P4. Medium, new: `unstable_concat` with an optional second object input now infers optional input (`utils.ts:21-23`, via `procedureBuilder.ts:39-44`).**
- Spec: *"Otherwise, a non-never TWith type will entirely replace TType"*
- `.input(z.object({a})).unstable_concat(t.procedure.input(z.object({b}).optional()))` inferred `{a} | {a; b}` before and `{a; b} | undefined` now.
- The first parser still requires `a`, so passing `undefined` should fail at runtime (from reading `createInputMiddleware`; not run).
- The type change is verified with tsc. The nullish guard above should fix it (not verified).

**P5. Low: the "unless TWith is never" rule doesn't work (`utils.ts:8-9, 29`).**
- Spec: *"a non-never TWith type will entirely replace TType"*, and the new doc comment says *"unless TWith is never"*, which implies `TType` survives.
- `Overwrite<string, never>` is actually `never`, because the conditional distributes over `never`. The `: TType` branch on line 29 is unreachable.
- The result is the same as before; only the comment and the dead branch are new. Verified with tsc.
- Fix: remove the claim and the dead branches, or wrap the check as `[TWith] extends [never] ? TType : …`.

### (a) Missing or partial

P6–P8 are **pre-existing**, but the title promises *"inference fix for inputs with middleware"*. All are verified with tsc, in `utils.ts:11-20`.

**P6. High: branded primitives are still mangled.**
- Spec: *"Overwrite<string,string> resulted in a mangled object type … (e.g. 'charCodeAt')"*
- `string & Brand` extends `object`, so it takes the key-merge path.
- With `.input(z.string().brand<'id'>()).use(...)`, the resolver's `input` is the `charAt`/`charCodeAt` object and is not assignable to `string`.
- The router output of that `input` is `{[x: number]: string; length: number}`.
- Fix: test for primitives first (`TType extends string | number | boolean | bigint | symbol ? TWith : …`).

**P7. Medium: arrays, tuples, `Date` and functions are still mangled.**
- Spec: *"keys are only iterated and overwritten in the case of objects"*
- `z.array(z.string())` and `z.date()` with `.use()` still produce expanded method-bag objects. A function type becomes `{}`.
- Fix: merge only plain records, and return `TWith` for arrays, functions and built-ins.

**P8. Medium: discriminated unions become a cross-product.**
- Spec: *"inference fix for inputs with middleware"*
- `{type:'a'; x} | {type:'b'; y}` with `.use()` also gains `{type:'b'; x; y}` and `{type:'a'; x; y}`.
- Fix: don't merge when a middleware leaves the input type unchanged.

**P9. Low, new test file: coverage is thin.**
- Spec (PR checklist): *"added or updated the tests"*
- In `packages/tests/server/regression/issue-5020-inference-middleware.test.ts`, `voidWithMiddleware` (lines 13–17) is declared but never asserted.
- Nothing covers object, optional, branded or `ctx` shapes.
- Leftover `// ^?` comments remain.

**Behaves correctly:** plain `string` with `.use()` or `unstable_concat`, optional `string` with `.use()` (the old result was mangled), and `z.any()` input.

---

**Summary:** Standards has 3 findings (no hard violations, 3 judgement calls); the worst is the doc comment that misstates what happens when `TWith` is `never` (S2). Spec has 9 findings; the worst is that a nullish `ctx` override now wipes the context type, although the runtime keeps it (P1).
