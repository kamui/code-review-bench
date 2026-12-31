src/error/__tests__/GraphQLError-test.js:L58: 🟡 risk: `new Error('original')` has a `stack`, so "creates new stack if original error has no stack" now takes the `originalError.stack` branch and still passes without testing the fallback. Use `const original: any = new Error('original'); original.stack = undefined;`.

src/error/GraphQLError.js:L94: 🔵 nit: implementation `GraphQLError` still types `nodes` without `| null`, unlike the `declare class` constructor at L25. Add `| null` so the two signatures match.
