`src/error/__tests__/GraphQLError-test.js:L58`: 🟡 risk: `new Error('original')` has a `.stack`, so "creates new stack if original error has no stack" now duplicates the test above and never hits the no-stack fallback. Changing the guard to `if (originalError)` in `GraphQLError.js` fails the old test, passes this one. Keep the stackless object: `const original: any = { message: 'original' };`, and assert `original.stack` is undefined.

`src/error/GraphQLError.js:L94`: 🔵 nit: `null` added to `nodes` in the `declare class` constructor (L25) but not in the implementation signature, so the two drift and the body is typed as if `null` never arrives. Add `| null` here too.

`src/jsutils/__tests__/inspect-test.js:L31`: 🔵 nit: bare `$FlowFixMe` hides which error is suppressed and when it can go. Append the reason or Flow issue link, as `isInteger.js:14` does.

`src/error/__tests__/printError-test.js:L62-78`: 🔵 nit: `opA`/`opB` hold `ObjectTypeDefinition` nodes, not operations. Rename to `typeDefA`/`typeDefB`.
