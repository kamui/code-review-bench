## Standards

Reviewed `main...review-head`.

### (a) Documented-standard violations

No hard violations. `CONTRIBUTING.md` documents little about code style: tests live in `packages/tests`, and regression tests can be run by issue number. The new `issue-5020-…` file fits both. The PR template asks for tests, which were added. The type is `@internal`, so docs don't appear to be needed.

### (b) Baseline smells (all judgement calls)

**1. Possible Speculative Generality / Duplicated Code** (judgement call)
`packages/server/src/core/internals/utils.ts`, lines 21–30.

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

- **What:** The same "replace with `TWith`" fallback is written twice. The fallback arms (`: never` on lines 24 and 30, `: TType` on line 29) can't be reached. `TWith` is a naked type parameter, so it distributes, and `never` yields `never` before any false arm is taken.
- **Why it matters:** The two copies end differently (`never` and `TType`), which suggests a behavioural difference that doesn't exist. The doc comment's "unless TWith is never" (lines 8–9) doesn't say what happens in that case, and `: TType` suggests `TType` is kept, when the result is `never`.
- **Fix:** Collapse to `TType extends object ? TWith extends object ? {…} : TWith : TWith`. State in the comment that a `never` `TWith` yields `never`. If keeping `TType` was the intent, it needs a non-distributive `[TWith] extends [never]` check.

**2. Possible Speculative Generality (unused test fixture)** (judgement call)
`packages/tests/server/regression/issue-5020-inference-middleware.test.ts`, lines 13–18.

- **What:** `voidWithMiddleware` is defined, but its input and output types are never asserted.
- **Why it matters:** It looks like coverage for the no-input-with-middleware case but checks nothing about it beyond the router compiling.
- **Fix:** Assert its `AppRouterInputs` and `AppRouterOutputs` types, or delete it.

**3. Possible Mysterious Name (test labels)** (judgement call)
`packages/tests/server/regression/issue-5020-inference-middleware.test.ts`, lines 22 and 26.

- **What:** `describe('inferRouterInputs')` also asserts `inferRouterOutputs`, and `test('string')` doesn't say that it checks inference through middleware.
- **Why it matters:** A failure report won't point to the regression.
- **Fix:** Use something like `describe('inference with middleware')` and `test('string input and output are preserved after .use()')`.

No other baseline smells were found. This reviewer did not run the compiler or tests; its points about type behaviour come from reading the code.

## Spec

The spec is the PR title and the message of commit `7dc04a7e`; there is no originating issue.

The stated `z.string().input().use()` case is fixed. There is one regression in `ctx` typing, and the fix is incomplete for some inputs.

The whole `packages/tests` project type-checks on head (exit 0), with `@trpc/server` resolving to head source and no `dist` files. Against merge-base source, the new test fails at lines 36–37, so it does detect the original bug.

### (c) Implemented, but wrong

**1. High: a non-object `ctx` in `next()` now wipes or poisons the context type (regression)**
- **Location:** `packages/server/src/core/internals/utils.ts:21-23`, applied to `ctx` at `packages/server/src/core/internals/procedureBuilder.ts:38` and `packages/server/src/core/middleware.ts:65,103`.
- **Spec:** "Otherwise, a non-never TWith type will entirely replace TType".
- **Problem:** the code does what this line says, but `Overwrite` also merges `ctx`, and at runtime `ctx` is never replaced. `procedureBuilder.ts:372-373` does `{ ...callOpts.ctx, ...nextOpts.ctx }`, so spreading `undefined` or `null` keeps the old context.
- **Examples**, with root ctx `{ user: string; extra?: { a: number } }`, each followed by `.query(({ ctx }) => ctx.user)`:

| Middleware call | Head result | Merge-base |
|---|---|---|
| `o.next({ ctx: o.ctx.extra })` | `'ctx' is possibly 'undefined'` | compiles |
| `o.next({ ctx: flag ? { b: 1 } : null })` | `'ctx' is possibly 'null'` | compiles |
| `o.next({ ctx: o.ctx as unknown })` | `Property 'user' does not exist on type '{}'` | compiles |

- **Why it matters:** middleware that compiled before now breaks, and the types disagree with runtime behaviour.
- **Fix:** keep the old merge for `ctx`, where a non-object `TWith` leaves `TType` intact. Use the replace behaviour only for `_input_in` and `_input_out`, for example through a separate `OverwriteInput` type.
- **Verified:** compiler, on head and merge-base.

**2. Low: `never` does not keep `TType`**
- **Location:** `packages/server/src/core/internals/utils.ts:9` (comment) and `:21-30`.
- **Spec:** "a non-never TWith type will entirely replace TType". The new doc comment says the same: "unless TWith is never".
- **Problem:** `Overwrite<string, never>` gives `never`, not `string`. Conditional types distribute over `never`, so the `: TType` branch at line 29 can never produce `TType`.
- **Fix:** test `[TWith] extends [never] ? TType : …` first, or remove the claim and the dead branch.
- **Verified:** compiler. The merge-base also gave `never`, so this is not a regression.

### (a) Missing or partial

**3. Medium: branded strings and arrays are still mangled**
- **Location:** `packages/server/src/core/internals/utils.ts:11-20`.
- **Spec:** "Overwrite<string,string> resulted in a mangled object type … keys are only iterated and overwritten in the case of objects." The PR title is "inference fix for inputs with middleware".
- **Branded string:** `.input(z.string().brand<'Id'>()).use(o => o.next())` still gives a mapped object with `charAt`, `charCodeAt` and so on, because `string & BRAND` extends `object`. Passing `input` to `(s: string) => void` is a type error. This is the same symptom the commit set out to fix.
- **Array:** `.input(z.array(z.string()))` with middleware still gives a mapped object with `[x: number]`, `push`, `[unscopables]` and so on, including in `inferRouterInputs`. It is still assignable to `string[]`, but the inferred type is not `string[]`.
- **Fix:** before the key-by-key branch, have primitives (including branded ones) and arrays return `TWith`, for example `TType extends string | number | boolean | bigint | symbol | readonly unknown[] ? TWith : …`.
- **Verified:** compiler. Both behave the same on the merge-base, so this is an incomplete fix, not a regression.

**Test gap (Low):** `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13-17` declares `voidWithMiddleware` but never asserts on it. Nothing covers optional, object or array inputs, or `ctx`, so finding 1 passes the suite.

### (b) Scope creep

None. The net diff is only the `Overwrite` change, its doc comment and one regression test. The edits from the earlier work-in-progress commits are fully reverted.

---

**Summary:** Standards: 3 findings, all judgement calls; the worst is the duplicated, partly unreachable fallback arms in `Overwrite`. Spec: 4 items (3 findings and 1 test gap); the worst is the High `ctx` typing regression.
