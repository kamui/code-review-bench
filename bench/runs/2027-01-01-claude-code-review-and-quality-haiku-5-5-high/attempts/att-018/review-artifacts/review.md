# Review: trpc/trpc#5017 — "fix(server): inference fix for inputs with middleware"

**Reviewed ref:** `review-head` = `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`, matching the pull-request head. Checkout clean (`git status --short` empty). Range `main...review-head`, merge-base `2abb2d5cd19740be37272dac6ad7fdd36244ae54`, 2 files, +57 / −3.

## Context

The change makes `Overwrite` (`packages/server/src/core/internals/utils.ts`) merge key-by-key only when both sides are objects. Otherwise the non-object side replaces the whole type. This targets inference for procedures with `.input()` followed by `.use()`. The pre-change `Overwrite` iterated over the keys of primitives, so `Overwrite<string, string>` produced a garbled object type. That defect already exists on `main` and this PR fixes it, so it is not a regression.

## Five axes

**1. Correctness — sound for the stated cases.** A type-level probe ran with `tsc --strict` against standalone copies of the old and new definitions, in the work directory:
- `Overwrite<{a:1},{b:2}>` gives `{a:1; b:2}`, and a shared key takes the `TWith` type.
- `Overwrite<string,string>` gives `string`. On `main` it gives an object with `charCodeAt` and similar members.
- `Overwrite<{a:1}, string>` gives `string`.
- `never` propagates on either side, matching the doc comment.
- `{}` merged with an object is unchanged.

Two behaviour changes beyond the stated intent are not covered by any assertion:
- A non-object `TWith` now replaces an object `TType` outright. `Overwrite<{a:1}, undefined>` gives `undefined`, where `main` merged the keys.
- `any` as `TType` now yields a union of the mapped type and `TWith`. On `main` it yielded only the index-signature mapped type.

I did not confirm whether either path is reachable from the repository's own types.

**2. Readability & simplicity — the nested conditional has no-op layers.** The `TWith extends any ? TWith : …` wrappers are inert. For non-`never` members, they return `TWith` unchanged, and for `never` the result is already `never`. A probe confirmed that the following is equivalent to the PR's version on unions, `never`, `string`, `undefined` and `unknown`:

```ts
type Overwrite<TType, TWith> = TType extends object
  ? TWith extends object
    ? { [K in keyof TType | keyof TWith]: K extends keyof TWith ? TWith[K] : K extends keyof TType ? TType[K] : never }
    : TWith
  : TWith;
```

**3. Architecture — fits.** The change stays inside the existing internal helper and keeps its callers unchanged. No new abstraction is introduced.

**4. Security — no concern.** This is type-level only. No runtime behaviour changes.

**5. Performance — no concern.** Type-level only, with a few extra conditional checks.

## Verification story

- The added regression test `packages/tests/server/regression/issue-5020-inference-middleware.test.ts` asserts that input and output of `strWithMiddleware` are `string`. I did not confirm that it fails on `main`. Vitest is unavailable under this policy, and a condition-inversion experiment needs an explicit go-ahead for a disposable copy, which was not given. The probes above check the helper in isolation, not the test file.
- The type-level probe covers the helper only. It does not type-check the repository test file.

## Findings

- **Consider:** `packages/server/src/core/internals/utils.ts:11` — The two new non-object branches change behaviour for `undefined`, `void`, `unknown`, and `any` inputs, and no test pins that behaviour. Either assert the intended result for one non-object case, or note in the doc comment that a non-object `TWith` replaces `TType` entirely, including for `undefined`.
- **Optional:** `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:13` — `voidWithMiddleware` is declared but never asserted, so the non-object branch the PR adds has no test. Either add an assertion for it or remove it. Removing it is a deletion, so please confirm first.
- **Nit:** `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:8` — A stray `// ^?` hover marker is left inside the builder chain. A second one sits at line 34. Remove both.
- **Optional:** `packages/server/src/core/internals/utils.ts:11` — The nested conditional has inert `extends any` layers. The simplified form shown in section 2 is equivalent and removes the `TType extends any` fallback. It is a simplification, not a correctness fix.
- **Nit:** `packages/server/src/core/internals/utils.ts:5` — The `@internal` tag sits above the description text. Move the tag to the end of the JSDoc block.
- **FYI:** Pull-request description — The body is the unfilled template: "Closes #" is blank and the "Changes" section is empty. The test file is named `issue-5020` but the PR links no issue, while the earlier review threads refer to `issue-5017`. Seven of eight commits carry messages such as "wip", "ok", "nah", "revert", "col", and "rename". Only the final commit message is descriptive. The change-description standard in this skill is not met by the PR body or the commit history. Squash merge would have addressed the commit history.
- **FYI (pre-existing, not a regression):** `packages/server/src/core/internals/utils.ts` on `main` — `Overwrite` mangled primitive `TWith` types. This PR fixes that defect.

## Merge recommendation

**Approve.** The change fixes a real inference defect, the core logic is correct for the stated cases, and no finding is a blocker. The Consider and Optional items are follow-ups, not merge requirements. The PR is already merged per the packet, so this recommendation is for the reviewed head.
