src/error/__tests__/GraphQLError-test.js:L58: 🟡 risk: `new Error('original')` has `.stack`, so no-stack branch (`GraphQLError.js:195`) no longer tested; test name now false. Use `const original: any = { message: 'original' };` to keep branch covered.

src/jsutils/__tests__/inspect-test.js:L31: ❓ q: why `// $FlowFixMe` on `inspect('"')`? If it hides a real gap in `inspect`'s type, fix the type; otherwise note what Flow rejects.
