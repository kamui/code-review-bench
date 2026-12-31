`src/error/__tests__/GraphQLError-test.js:L58`: 🟡 risk: `new Error('original')` has a `stack`, so "creates new stack if original error has no stack" now hits the copy-stack branch (`GraphQLError.js:L195`), same as the test above. No-stack fallback loses coverage and can break with tests green. Keep stackless input: `const original: any = { message: 'original' };`.

`src/error/GraphQLError.js:L94`: 🔵 nit: `null` added to `nodes` in declared constructor (L25) but not in the `GraphQLError` function signature, so the two disagree. Add `| null` here too.

`src/error/__tests__/printError-test.js:L62-78`: 🔵 nit: `opA`/`opB` hold `OBJECT_TYPE_DEFINITION` nodes, not operations. Rename to `typeA`/`typeB`.
