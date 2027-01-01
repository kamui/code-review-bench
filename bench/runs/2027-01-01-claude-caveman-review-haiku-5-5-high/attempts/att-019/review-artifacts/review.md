src/error/__tests__/GraphQLError-test.js:L58: 🟡 risk: "creates new stack if original error has no stack" now uses `new Error('original')`, which has `.stack`. No-stack branch in `GraphQLError` (`originalError && originalError.stack`) no longer tested; test name now false. Use `const original: any = { message: 'original' };` to keep that case covered.

src/jsutils/__tests__/inspect-test.js:L31: 🔵 nit: bare `// $FlowFixMe` hides error on `inspect('"')` with no reason. Fix underlying type or say why suppression needed.
