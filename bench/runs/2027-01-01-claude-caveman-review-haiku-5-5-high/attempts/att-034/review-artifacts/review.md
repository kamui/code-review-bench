Overwrite fix reads correct; `tsc --noEmit` on `packages/tests` clean. Test file nits below.

packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L13: 🟡 risk: `voidWithMiddleware` declared, never asserted. No-input + middleware path untested. Add `expectTypeOf` assertion on `AppRouterInputs['voidWithMiddleware']` or drop procedure.

packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L1: ❓ q: file named `issue-5020-…` but PR is #5017. Which issue is this? Rename if typo.

packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L8: 🔵 nit: scratch `// ^?` hover marker left in chain. Remove.

packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L34: 🔵 nit: scratch `//   ^?` hover marker left in test body. Remove.

packages/tests/server/regression/issue-5020-inference-middleware.test.ts:L25: 🔵 nit: `async` on `test('string', ...)` does nothing. Drop.
