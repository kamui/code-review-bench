## Standards

No documented coding-standards source files were identified, so there are no hard standards violations to report.

Possible baseline smells, all judgement calls:

- **Duplicated Code** — `printError-test.js` repeats the same parse-and-extract sequence for both documents: `const docA = parse(...)` / `const opA = docA.definitions[0]` and `const docB = parse(...)` / `const opB = docB.definitions[0]`, followed by matching invariants and field extraction. This could be extracted into a shared helper.
- **Mysterious Name** — in that same hunk, `opA` and `opB` suggest operation definitions, but the invariant checks for `Kind.OBJECT_TYPE_DEFINITION`. Names such as `objectTypeA` and `objectTypeB` would describe what the values hold.

## Spec

No spec available.

Summary: Standards: 2 possible-smell findings; worst issue is the duplicated extraction logic. Spec: 0 findings; no spec available.
