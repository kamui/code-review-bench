src/error/__tests__/GraphQLError-test.js:L58: 🟡 risk: `new Error('original')` has a `stack`, so "creates new stack if original error has no stack" now takes the `originalError.stack` branch. It still passes, but no longer tests the fallback. Use `const original: any = new Error('original'); delete original.stack;`.

src/error/GraphQLError.js:L94: 🔵 nit: declared constructor now accepts `null` for `nodes`, but the `GraphQLError` implementation signature still doesn't. Add `| null` there so the two match.

src/jsutils/__tests__/inspect-test.js:L31: 🔵 nit: bare `$FlowFixMe` hides any type error on the next line without saying why. Replace ``String.raw`"\""` `` with `'"\\""'` and drop the suppression, or state the reason in the comment.
