src/error/__tests__/GraphQLError-test.js:L58: 🟡 risk: `new Error('original')` has a `stack`, so "creates new stack if original error has no stack" now takes the reuse-`originalError.stack` branch, same as the test above. The no-stack fallback is no longer covered here, and the test still passes. Keep the stackless object and cast it: `const original: any = { message: 'original' };`.

src/error/GraphQLError.js:L25: 🔵 nit: `null` added to `nodes` in the `declare class` constructor only; the implementation signature at L94 still says `| void`. Add `| null` at L94 too.

src/jsutils/__tests__/inspect-test.js:L31: 🔵 nit: bare `$FlowFixMe` gives no reason and suppresses every Flow error on the next line. Drop `String.raw` and the suppression: `expect(inspect('"')).to.equal('"\\""');`.
