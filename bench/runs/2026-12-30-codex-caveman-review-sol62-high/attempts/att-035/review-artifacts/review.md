src/error/__tests__/GraphQLError-test.js:L58: 🟡 risk: `new Error('original')` supplies a stack, so this test exercises stack reuse and misses regressions in fallback stack creation. Set `original.stack = ''` before constructing `GraphQLError` and assert `e.stack` is a nonempty string.

src/jsutils/__tests__/inspect-test.js:L31: 🔵 nit: `$FlowFixMe` suppresses Flow checks for the whole assertion. Replace the `String.raw` template with the equivalent literal `'"\\""'` and remove the suppression.
