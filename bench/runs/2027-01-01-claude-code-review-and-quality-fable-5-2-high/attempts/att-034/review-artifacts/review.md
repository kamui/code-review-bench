## Review: fix(server): inference fix for inputs with middleware (trpc/trpc#5017)

**Verdict: Request changes.** The fix is right for its target case, but it introduces one verified typing regression on the context path, and the new type's doc comment describes behaviour it does not have. Both are small to address.

**Reviewed ref:** `review-head` at `7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`, range `main...review-head` (merge-base `2abb2d5cd19740be37272dac6ad7fdd36244ae54`). `git status --short` was empty before and after the review, and nothing was written to the clone.

### Context

- **What it does:** `Overwrite<TType, TWith>` used to map key-by-key over any two types, so `Overwrite<string, string>` produced an object listing `String`'s members. Any middleware on a procedure with a primitive input hit this through `CreateProcedureReturnInput` (`packages/server/src/core/internals/procedureBuilder.ts:39-44`).
- **The change:** key-by-key merging now happens only when both sides extend `object`; otherwise `TWith` replaces `TType`.
- **Intent source:** the PR body is the unfilled template, so intent comes from the title, the last commit message and the review thread.
- **Size:** 2 files, +57 / −3. One logical change with a regression test.

### What the change gets right

Checked at head with scratch files type-checked against the clone's sources:

- **Primitive inputs behind a middleware now infer correctly:** `z.string()`, `z.number()`, `z.boolean()`, `z.enum()`, `z.string().brand()`, `z.string().optional()`, `z.unknown()` and `z.any()`.
- **Optional and nullable object inputs keep their `undefined` / `null`.** Head gives `{ a: string } | undefined` for `z.object({ a: z.string() }).optional()` plus a middleware. A standalone copy of the base type gives `{} | { a: string }` for the same arguments, so this is a second fix the PR does not mention.
- **Context merging for object contexts is unchanged:** `next({ ctx: { bar: 1 } })` on a `{ foo: string }` context still resolves to `{ foo: string; bar: number }`.

### Findings

Ordered by leverage. Findings 1 to 4 and 7 are about this change; 5 and 6 are pre-existing and labelled as such.

#### 1. `packages/server/src/core/internals/utils.ts:21-24` — regression: a non-object `ctx` passed to `next()` now replaces the context type, while the runtime still merges

`Overwrite` also computes `_ctx_out` (`procedureBuilder.ts:38`, `middleware.ts:65`, `middleware.ts:103`) and the `ctx` handed to resolvers and middlewares (`utils.ts:71`, `middleware.ts:136`). With the new object / non-object branch, `Overwrite<Ctx, undefined>` is `undefined`; on base it was `Ctx`.

The runtime does `{ ...callOpts.ctx, ...nextOpts.ctx }` (`procedureBuilder.ts:371-374`), so the context is never `undefined`. The type now disagrees with it.

Type-checked at head from a scratch file:

```ts
const t = initTRPC.context<{ foo: string }>().create();
declare const maybeExtra: { bar: number } | undefined;

t.procedure
  .use((o) => o.next({ ctx: maybeExtra }))
  .query(({ ctx }) => ctx.foo);
// head: ctx is `{ foo: string; bar: number } | undefined`
//       error TS18048: 'ctx' is possibly 'undefined'.
```

- **Base comparison:** a standalone copy of the base type, composed the same way, gives `{ foo: string } | { foo: string; bar: number }` for that slot, which compiles. I did not type-check a base checkout end to end.
- **Plain `undefined`:** `next({ ctx: undefined })` gives `ctx: undefined` at head and `{ foo: string }` with the base type.
- **Scope:** only middlewares whose `next({ ctx })` argument is, or may be, `undefined`, `null` or a primitive. That is uncommon, but it compiled before, and the error surfaces in the resolver rather than at the middleware.
- **Also affected:** `Overwrite` is re-exported from `packages/server/src/internals.ts:11`, so any outside importer sees the same change for non-object arguments. Nothing else in this repository imports it.

**Suggested fix:** "replace wholesale" is the right rule for inputs and the wrong one for context. Two options:

- Return `TType` instead of `TWith` on line 23 (object `TType`, non-object `TWith`). On scratch copies this keeps `Overwrite<string, string>` as `string`, keeps `A | undefined` and `A | null` for optional and nullable objects, and gives `Ctx | { foo; bar }` for the case above. Not run against the repository's suite.
- Leave `Overwrite` key-wise only and apply the replace rule at the two input slots in `CreateProcedureReturnInput`.

Either way, add a context assertion so this stays pinned.

#### 2. `packages/server/src/core/internals/utils.ts:6-9` and `21-30` — the doc comment and the `: TType` fallback describe behaviour the type does not have

- **The claim:** the comment says `TWith` replaces `TType` "unless TWith is never", and `: TType` on line 29 reads as the implementation of that.
- **What happens:** the `TWith extends …` conditionals distribute, so `never` short-circuits before any branch is chosen. At head, `Overwrite<string, never>` and `Overwrite<{ a: string }, never>` are both `never`.
- **Unreachable branches:** `: never` on line 24, `: TType` on line 29 and `: never` on line 30.
- **Always-true checks:** `TWith extends any` (lines 21 and 26) and `TType extends any` (line 25), because the outer conditional has already distributed over the same parameter.

This form gave identical results to head on 25 argument pairs (primitives, unions, `never`, `any`, `unknown`, `{}`, arrays) in a scratch equality check:

```ts
export type Overwrite<TType, TWith> = TType extends object
  ? TWith extends object
    ? {
        [K in keyof TType | keyof TWith]: K extends keyof TWith
          ? TWith[K]
          : K extends keyof TType
          ? TType[K]
          : never;
      }
    : TWith
  : TWith;
```

**Suggested fix:** collapse to the form above and drop "unless TWith is never" from the comment. If keeping `TType` for a `never` `TWith` is wanted, it needs a non-distributive check such as `[TWith] extends [never] ? TType : …`.

```
DEAD CODE IDENTIFIED:
- `: never` at utils.ts:24 — unreachable
- `: TType` at utils.ts:29 — unreachable
- `: never` at utils.ts:30 — unreachable
- `TWith extends any` at utils.ts:21 and 26, `TType extends any` at utils.ts:25 — always true
→ Safe to remove these?
```

#### 3. **Consider:** `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:25-39` — the test reaches the new branches only with `Overwrite<string, string>`

The test does discriminate the bug: the base type's result for `<string, string>` fails `toBeString()`. It pins little beyond that.

- **Mutations it cannot see.** On scratch copies of the head type, each of these still yields `string` for `<string, string>`:
  - line 28 returning `TType` instead of `TWith`;
  - line 23 returning `never`;
  - line 23 returning `TType`.

  Whether another test in the suite would catch them is unknown (see Verification).
- **Missing cases:**
  - a middleware after `z.object({ … }).optional()` and `.nullish()`, asserting `undefined` / `null` survive;
  - a middleware after `z.union([z.string(), z.object({ … })])`;
  - one non-string primitive;
  - the context case from finding 1.
- **Loose matcher.** `toBeString()` also accepts `any` and the literal `'a'` (checked against the vitest 0.32.0 types in the clone). `toEqualTypeOf<string>()` pins the exact type.
- **Unasserted fixture.** `voidWithMiddleware` (lines 13-17) is declared but never asserted. Head infers `void | undefined` for its input; assert that or remove the procedure.

#### 4. **Nit:** `packages/tests/server/regression/issue-5020-inference-middleware.test.ts:8` — leftovers in the test file

- `// ^?` twoslash markers on lines 8 and 34.
- `async` with no `await` on line 25.
- The `describe` is named `inferRouterInputs` but also asserts outputs, and the test is named only `string`. Sibling regression tests name the issue in the test title, for example `issue-4947-merged-middleware-inputs.test.ts:9`.

#### 5. **Consider:** `packages/server/src/core/internals/utils.ts:11-12` — pre-existing, not a regression: array, tuple and `Date` inputs behind a middleware still take the key-by-key branch

Arrays, tuples and `Date` extend `object`, so they are still expanded member by member. At head, `t.procedure.input(z.array(z.string())).use((o) => o.next())` infers its input as `{ [x: number]: string; concat: …; length: number; … }`; `z.tuple` and `z.date()` behave the same way.

- **Why it is pre-existing:** the object / object branch is textually identical to the base's only branch.
- **Impact:** cosmetic. At head `string[]` and `Date` are assignable to and from the expanded types, so callers still compile; hovers are unreadable and the array form is not identical to `string[]` under a strict equality check.
- **Why mention it:** the PR title reads as "inputs with middleware are fixed", and this is the same symptom for the next most common input shapes.
- **Suggested fix:** `Simplify` (`packages/server/src/types.ts:60`) already special-cases `any[] | Date`; the same guard ahead of the mapped type would cover it. Reasonable as a follow-up.

#### 6. **FYI** `packages/server/src/core/internals/utils.ts:14-20` — pre-existing: union inputs come out as a cross product

Both parameters distribute, so a two-member union merged with itself yields four members. At head a discriminated-union input behind a middleware becomes `{ a; k: "a" } | { a; b; k: "b" } | { a; b; k: "a" } | { b; k: "b" }`, and an optional object prints `{ a: string }` twice. Same branch as base; no action needed in this PR.

#### 7. **Nit:** the change description is the unfilled PR template

- "Closes #" is blank although the test file is named for issue 5020.
- Seven of the eight commit messages are `wip`, `ok`, `nah`, `revert`, `col`, `rename`.
- The last commit's body is a good description of the change. Use it for the squash message and link the issue.

### Axes with no findings

- **Security:** type-level change only; no runtime code, input handling or dependency changes.
- **Performance:** no runtime effect. The added conditional layers are shallow; the tests package type-checks in about 8 seconds at head. I did not time the base.
- **Architecture:** the helper stays in its existing module with the same callers. The structural concern is finding 1: one helper now serves two slots that want different rules.

### Verification

- **Type-check at head:** `./node_modules/.bin/tsc --noEmit -p tsconfig.json` in `packages/tests` exits 0.
- **Runtime suite:** not run. vitest was outside this review's allowance and `expectTypeOf` is a no-op at run time, so tsc is the discriminating check.
- **Probes:** every "at head" statement above comes from scratch TypeScript in the private work directory, type-checked with the clone's tsc 5.1.3 against `packages/server/src`.
- **Base comparisons:** made with a standalone copy of the base `Overwrite`, not a base checkout.
- **Condition-inversion experiment: not performed.** It needs a mutated copy of the source run through the suite, and this review was not permitted to modify the clone or test a disposable copy of it. Finding 3 substitutes mutated standalone copies of the type evaluated on the one argument pair the new test supplies. That shows what the new test cannot distinguish, not what the whole suite would catch.
- **Author's verification story:** none recorded; the PR checklist is unticked. The only prior review note is that the `strWithMiddleware` assertion was failing before the last commit.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements (primitive inputs with middleware)
- [ ] Edge cases handled — finding 1 (non-object `ctx`); finding 5 (arrays, `Date`; pre-existing)
- [x] Error paths handled (not applicable: type-level change)
- [ ] Tests cover the change adequately — finding 3

#### Readability
- [x] Names are clear and consistent
- [ ] Logic is straightforward — finding 2
- [ ] No unnecessary complexity — finding 2

#### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies
- [ ] Appropriate abstraction level — finding 1
- [x] Refactors reduce complexity rather than relocate it (not a refactor)
- [x] No feature logic in shared modules; file stays within a healthy size (95 lines)

#### Security
- [x] No secrets in code
- [x] Input validated at boundaries (not applicable)
- [x] No injection vulnerabilities
- [x] Auth checks in place (not applicable)
- [x] External data sources treated as untrusted (not applicable)

#### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

#### Verification
- [x] Tests pass — type-check only; runtime suite not run
- [ ] Build succeeds — not run
- [x] Manual verification done — scratch type probes at head

#### Verdict
- [ ] **Approve** — Ready to merge
- [x] **Request changes** — Issues must be addressed

Required before merge: findings 1 and 2. Findings 3 and 5 are suggestions, 4 and 7 are nits, and 6 is informational. If the author decides the context behaviour in finding 1 is acceptable, an explicit note saying so, with a test pinning it, would resolve it.
