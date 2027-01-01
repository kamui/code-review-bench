# Review: trpc/trpc#5017 "fix(server): inference fix for inputs with middleware"

Reviewed ref: `review-head` = `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`. Clone checked clean before and after (`git status --short` empty). Range `main...review-head`: 8 commits, 2 files (`packages/server/src/core/internals/utils.ts`, new `packages/tests/server/regression/issue-5020-inference-middleware.test.ts`). The PR is already merged, so this review is retrospective.

## Verdict

**Approve with required follow-up.** The core fix is sound: `Overwrite<string, string>` no longer produces a mangled key-wise object, and key-wise merging for two objects is preserved. One edge-case type regression was introduced (finding 1), and the added test does not cover it (finding 2).

## Findings

1. `packages/server/src/core/internals/utils.ts:21` (introduced by this change): **Optional chained inputs now drop the previous object.** `Overwrite<{ a: string }, { b: number } | undefined>` now resolves to `{ a: string; b: number } | undefined`; on `main` it resolved to `{ a: string; b: number } | { a: string }`. The distributed `undefined` member replaces the whole `TType`, so the combined input type admits `undefined` even though an earlier `.input(z.object({ a }))` requires `a`. Verified by tsc on a scratch copy of the type, not through the repo's procedure builder or test suite. Fix: decide explicitly how an optional `TWith` combines with `TType`. A candidate is `Overwrite<TType, Exclude<TWith, undefined>> | (undefined extends TWith ? TType : never)`, which gives the `main` result for this case, but it needs confirming against the intended `.input()` chaining semantics, and a test should pin it.

2. `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13`: **Test gap.** `voidWithMiddleware` is declared but never asserted. The only assertions are `string` input and output for `strWithMiddleware`. Nothing exercises the object-merge branch (both sides objects, key-wise) or the optional-input case from finding 1. Add assertions for `voidWithMiddleware`, an object-merge case (`{ a }` then `{ b }` gives `{ a; b }`), and the optional-input case.

3. **Consider:** `packages/server/src/core/internals/utils.ts:11`: The type can be reduced. Candidate:

   ```ts
   export type Overwrite<TType, TWith> = TType extends object
     ? TWith extends object
       ? { [K in keyof TType | keyof TWith]: K extends keyof TWith ? TWith[K] : K extends keyof TType ? TType[K] : never }
       : TWith
     : TWith;
   ```

   This was checked with tsc to be equivalent to the new definition on seven cases (string/string, object/any, any/object, union of object and string, never on either side, unknown). The `TWith extends any` wrappers and the `: TType` fallback are unreachable: a naked type parameter distributes over `never`, and `extends any` is always true for non-`never` types. The reduction removes two conditional levels and one dead branch.

4. **Pre-existing:** `packages/server/src/core/internals/utils.ts:11`: Arrays, functions and other object types still go through key-wise merging. `Overwrite<string[], number[]>` resolves to an object type carrying both arrays' members (`[x: number]`, `copyWithin`, and so on), not `number[]`. `main` does the same. The new doc comment ("only overwrites properties when both types are objects") suggests arrays are handled, and they are not. Fix: treat arrays and functions as opaque values and check for them before the object branch. This PR does not need to fix it, but the doc comment should not claim it.

5. **FYI:** `packages/server/src/core/internals/utils.ts:11`: `Overwrite<{ a: 1 }, any>` now resolves to `any`. On `main` it resolved to an index-signature object. This is probably better for `z.any()` inputs, but no test pins it.

6. **Nit:** `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:1`: The file name refers to issue 5020, while the PR is #5017, the review threads on the earlier revision referenced `issue-5017-...`, and the PR body links no issue. Align the number with the issue the PR actually fixes, or state it in the PR body.

7. **Nit:** `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:8` and `:34`: Leftover `// ^?` hover markers. Line 25: `test('string', async () => ...)` is marked `async` but has no `await`.

8. **Nit (process):** Five of the eight commit messages (`wip`, `ok`, `nah`, `revert`, `col`, `rename`) do not stand alone in history. The final commit message is good. The PR body is the unedited template: no description, no verification story, and the checklist is unchecked.

## Verification performed

- `cd packages/tests && ./node_modules/.bin/tsc --noEmit -p tsconfig.json` on `review-head`: no output, passes. The project includes `server/**`, so the regression test type-checks.
- Scratch tsc checks under `clone-work/scratch` (outside the clone):
  - The `main` definition of `Overwrite<string, string>` is not `string`, which confirms the bug the test targets.
  - The new definition matches the intended results for the cases above.
  - The simplification in finding 3 is equivalent on the tested cases.
  - The optional-input results in finding 1 were asserted explicitly.
- **Condition-inversion experiment: not performed.** The task does not explicitly permit testing a disposable copy of the repository, and the runtime vitest suite is not the discriminating check here. So it is not confirmed that the regression test fails on `main`. The type-level check of the `main` definition suggests it would catch the reported bug, but this is not confirmed end-to-end.
- Not verified at runtime: the chained `.input()` semantics behind finding 1. The claim that the earlier parser rejects `undefined` comes from reading the code, not from running it.

## Merge recommendation

**Approve with required follow-up.** The PR is already merged, so treat findings 1 and 2 as a follow-up change: settle the optional-input semantics and add the missing assertions. Findings 3 to 8 are optional or non-blocking.
