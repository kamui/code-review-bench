`src/error/__tests__/GraphQLError-test.js:L58: 🟡 risk: `original` now `new Error('original')`, which has `.stack` — test 'creates new stack if original error has no stack' duplicates L41-55 and no longer reaches the `originalError` without `stack` fallback in `GraphQLError`. Strip the stack after construction, e.g. `Object.defineProperty(original, 'stack', { value: undefined })`, and assert `e.stack` differs from `original.stack`.`

`src/error/GraphQLError.js:L25: 🔵 nit: `declare class` ctor now takes `null` for `nodes`, but the implementing `function GraphQLError` at L94 still says `$ReadOnlyArray<ASTNode> | ASTNode | void`. Add `| null` at L94 so both signatures match.`

`src/error/__tests__/GraphQLError-test.js:L22-26: 🔵 nit: `parse` + `invariant` at module scope — a throw here aborts file load instead of failing one test. Move fixture setup into a `before()` hook or a helper called inside `describe`.`

`src/error/__tests__/printError-test.js:L62: 🔵 nit: `opA`/`opB` (also L76) hold `OBJECT_TYPE_DEFINITION` nodes, not operations. Rename to `typeA`/`typeB`.`

`src/jsutils/__tests__/inspect-test.js:L31: 🔵 nit: bare `// $FlowFixMe` gives no reason. Append why (Flow rejects the `String.raw` tagged template) so it can be removed later.`
