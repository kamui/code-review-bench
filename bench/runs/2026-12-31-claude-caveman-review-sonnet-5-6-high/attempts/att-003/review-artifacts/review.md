src/error/__tests__/GraphQLError-test.js:L58: 🟡 risk: `new Error('original')` has a `stack`, so "creates new stack if original error has no stack" now takes the reuse-original-stack branch and still passes. Use `const original: any = { message: 'original' };`.

src/error/GraphQLError.js:L94: 🔵 nit: `declare class` constructor now accepts `null` for `nodes`, but the implementation signature doesn't. Add `| null` here to keep them in sync.

src/jsutils/__tests__/inspect-test.js:L31: 🔵 nit: unexplained `$FlowFixMe` can hide unrelated type errors on the next line. Drop it and write the expected value as `'"\\""'` instead of using `String.raw`.
