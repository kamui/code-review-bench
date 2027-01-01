Fix works: `Overwrite<unknown, string>` now `string` (was mangled). `tsc --noEmit` on `packages/tests`: clean.

`packages/server/src/core/internals/utils.ts:L11: 🟡 risk: arrays/functions also match `TType extends object`, so key-wise merge mangles them: `Overwrite<string[], number[]>` → plain object, not array. Pre-existing pattern, not from this PR. Exclude arrays/functions before object branch, return `TWith`.`

`packages/server/src/core/internals/utils.ts:L21: ❓ q: non-object `TWith` now replaces `TType` whole. `Overwrite<{a:string}, {b:number} | undefined>` → `{a,b} | undefined` (was `{a,b} | {a}`). Intended?`

`packages/server/src/core/internals/utils.ts:L25: ❓ q: `Overwrite<any, {b:number}>` now union `{b} | {[x:string]:any, …}` (was index-signature object only). Intended?`

`packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L25: 🟡 risk: only string inputs asserted; key-wise object branch untested. Add chained object `.input()` case expecting merged keys.`

`packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L1: ❓ q: file named `issue-5020`, PR is #5017, old thread cites `issue-5017`, PR body `Closes #` empty. Which issue does this fix? Link it or rename.`

`packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L25: ❓ q: assertions are type-only, vitest passes even if types regress. Does CI run tsc on `packages/tests`? If not, nothing catches regressions.`

`packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L8: 🔵 nit: stray `// ^?` hover markers here and L34. Drop.`

`packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L13: 🔵 nit: `voidWithMiddleware` defined, never asserted. Assert it or delete.`

`packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L25: 🔵 nit: `async` unused in `test('string', async () => …)`. Drop.`
