## Review: fix(server): inference fix for inputs with middleware (#5017)

### Context

The change restores `string` inference through pass-through middleware. The new test verifies both router input and output. Two other uses of `Overwrite` regress.

### Correctness

**Keep required procedure inputs required.** `packages/server/src/core/internals/utils.ts:21–23`

Apply a standalone middleware accepting `{ id: string } | undefined` and returning `opts.next()` to `.input(z.object({ id: z.string() }))`. The new branch distributes over the middleware’s union and adds `undefined` to both input types. TypeScript now accepts `client.read.query()` even though Zod rejects the missing argument, and flags `input.id` in the resolver. On `main`, the required object survived both merges.

Preserve the parser’s input and output types across `.use()` when middleware accepts a broader input. Keep parser composition in `unstable_concat` separate. Add a type test that reads `input.id` and expects a compiler error for the argumentless call.

**Preserve root context when a middleware update is optional.** `packages/server/src/core/internals/utils.ts:11–23`

With a root context of `{ requestId: string }`, calling `next({ ctx: patch })` where `patch` is `{ traceId: string } | undefined` now makes `ctx.requestId` fail with TS18048. The new fallback replaces the context with `undefined` on that union arm. The runtime spread in `procedureBuilder.ts:371–374` retains the root fields, as did the type on `main`.

Keep key-wise merging for context updates and scope primitive replacement to procedure inputs. Add a test that reads `ctx.requestId` after an optional update without a guard.

### Readability

**Optional:** **Clarify the handling of `never`.** `packages/server/src/core/internals/utils.ts:9–30`

The new documentation suggests a fallback when `TWith` is `never`. A distributive conditional over `never` produces `never` without reaching `: TType`. I verified that `Overwrite<string, never>` is `never` on both refs. Only the misleading explanation and redundant branches are new.

Remove the `extends any` checks and return `TWith` directly in the non-object branches. Document the existing `never` result.

### Architecture

The shared helper serves both procedure inputs and context updates. The two regressions show why those callers need different merge rules. No dependencies changed.

### Security

Runtime validation and authorization are unchanged. The invalid client call still goes through server validation.

### Performance

The production change is type-only and adds no runtime work.

### Verification

- Confirmed an empty `git status --short` and `HEAD` at `review-head` (`7dc04a7e94654dfad6ef1289dfe01a0a206fff3b`) before and after checking `main...review-head`.
- `packages/tests` passed `./node_modules/.bin/tsc --noEmit -p tsconfig.json`. Focused scratch type checks reproduced both regressions against the head APIs and compared the affected types with the `main` definition of `Overwrite`. They also confirmed the string fix.
- The packet records no author test or build results. I did not run a full build or runtime suite. The checkout was read-only, and the task did not authorize testing a disposable copy, so I skipped condition inversion.

### Verdict

- [x] **Request changes** — Fix both inference regressions before merging.
