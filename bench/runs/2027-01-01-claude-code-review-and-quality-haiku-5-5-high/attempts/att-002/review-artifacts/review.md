# Code review: trpc/trpc#5017, `main...review-head`

**Reviewed ref:** `review-head` at `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`. This matches the PR head. Merge-base is `2abb2d5cd19740be37272dac6ad7fdd36244ae54`, the same as the base SHA. The checkout was clean (`git status --porcelain` empty) before and after the review. Diff: 2 files, +57 / −3.

**Merge recommendation: Approve.** There are no Critical or Required items. The findings below are optional, nit, or informational. The packet records the PR as already merged, so this recommendation applies to the reviewed head.

**Method:** I reviewed the diff and the callers of `Overwrite` in the clone, and ran a type-level experiment in a scratch file. I did not start reviewer subagents, because the change is 57 lines. The runtime vitest suite was not run (unavailable per the execution policy).

## Findings

Ordered by leverage. No regressions were found. Pre-existing behavior is noted separately below.

**FYI:** The new `Overwrite` changes what happens when `TType` is an object and `TWith` is a non-object, non-never type. Such a `TWith` now replaces `TType` entirely. For example, `Overwrite<{a: number}, unknown>` was `{a: number}` and is now `unknown`. `Overwrite<{a: number}, undefined>` was `{a: number}` and is now `undefined`. This matches the new doc comment and the commit message ("a non-never TWith type will entirely replace TType"), so it is intended. In-repo callers are unlikely to hit it: the middleware default `_ctx_out` is `{}` (`packages/server/src/core/middleware.ts:120`). The only reachable case is a user-supplied non-object context. Worth knowing, no action required.
- `packages/server/src/core/internals/utils.ts:11-30`

**Optional:** The regression test covers only the string-input case through `.use()`. It has no direct assertions on `Overwrite` for the two semantics this PR defines: a primitive `TWith` over an object or symbol `TType` (`Overwrite<string, string>` is the reported bug), and the object-to-non-object replacement above. Adding `expectTypeOf<Overwrite<string, string>>().toEqualTypeOf<string>()` and an object-versus-primitive case would pin the intended behavior.
- `packages/server/src/core/internals/utils.ts:11`

**Optional:** The new `Overwrite` has no-op `extends any` wrappers. `TWith extends any ? TWith : never` is just `TWith`. Under the outer distributive check, `TType extends any ? (TWith extends any ? TWith : TType) : never` also reduces to `TWith`. The definition could be `TType extends object ? (TWith extends object ? {mapped} : TWith) : TWith`. I checked this form against the current definition on string/string, object/undefined, object/never, never/object, unions, unknown, and a unique symbol, and it matched on all of them. I did not check `any` as `TType`. This is about fewer lines, not a correctness problem.
- `packages/server/src/core/internals/utils.ts:21-29`

**Nit:** `voidWithMiddleware` (test line 13) is declared on the router but never asserted. The `// ^?` hover markers at lines 8 and 34 are leftover editor artifacts. Either assert the void-output case or delete the procedure, and delete the markers.
- `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13`

**Nit:** The PR body is the unfilled template. "Closes #" is blank, the Changes section is empty, and the checklist is unchecked. The test file is named `issue-5020-...`, but no issue is linked, and the PR is #5017. Link the issue, or name the file after the PR, and describe the change so the verification story is on record.

**FYI:** The head has seven commits with messages `wip`, `wip`, `ok`, `nah`, `revert`, `col`, `rename`. These are the non-descriptive messages the guidance warns about. The final commit message (`types/utils.ts/Overwrite: only overwrite keys of objects`) is good and explains the reasoning. The history is already merged, so this is for future practice.

## Pre-existing (not a regression)

On `main`, `Overwrite` mapped over the keys of a non-object `TType` (for example the `UnsetMarker` symbol) and of a string `TWith`, which produced mangled types such as `'charCodeAt'` keys. This PR fixes that. The bug existed before the change and is not a regression.

## Five axes

- **Correctness:** The fix addresses the reported case. I found no regression in the callers I read: `procedureBuilder.ts:36-45`, `middleware.ts:65,81,103,136`, and `utils.ts:71`. The behavior change above is intended.
- **Readability:** The three-level nested conditional is harder to read than needed. See the Optional simplification finding.
- **Architecture:** The change stays in the owning module (`core/internals/utils.ts`), and the exported surface is unchanged.
- **Security:** Not applicable. The change is type-only.
- **Performance:** Type-level only, with no runtime change. I did not measure compile-time cost.

## Verification

- **Clean ref:** Confirmed. `HEAD` is `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`, and `git status --porcelain` is empty before and after the checks.
- **Project type-check:** `packages/tests`, `tsc --noEmit -p tsconfig.json` at the reviewed head: exit 0, no output. This includes the new regression test.
- **Scratch type-level experiment** (`clone-work/scratch/overwrite-cases.ts`, run with the clone's tsc 5.1.3 under `--strict`): the current definition gives `string` for `Overwrite<string, string>`, and the reference (old) definition does not. For `Overwrite<{a}, undefined>` the new result is `undefined` and the old is `{a}`. For `Overwrite<{a}, unknown>` the new result is `unknown` and the old is `{a}`. `never` cases are unchanged. The simplified form matched the current definition on all eight cases listed above.
- **Regression test discrimination:** Not executed on a copy of `main`. The execution policy did not explicitly permit copying the repository to the work directory for a condition-inversion run, so I did not do one. By reasoning, `Overwrite<UnsetMarker, string>` takes the old mapped branch on `main`, so the string-input assertions in the new test would fail there. This is inferred from the type definition and was not executed.
- **Vitest:** Not run (unavailable).

## Limitations

- The condition-inversion experiment on a disposable repository copy was not performed, for the reason given above.
- Vitest was not run.
- I did not check `any` as `TType` in the simplification experiment.
