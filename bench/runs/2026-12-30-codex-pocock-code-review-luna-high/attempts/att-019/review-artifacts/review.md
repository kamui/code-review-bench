## Standards

No hard documented-standard findings. The Flow and formatting rules in `.eslintrc.yml` are tooling-enforced and excluded.

- **Judgement call — Duplicated Code** (`src/error/__tests__/printError-test.js:62–63 and 76–77`): the definition extraction and guard are repeated for both documents:

  ```js
  const opA = docA.definitions[0];
  invariant(opA && opA.kind === Kind.OBJECT_TYPE_DEFINITION && opA.fields);
  ```

  ```js
  const opB = docB.definitions[0];
  invariant(opB && opB.kind === Kind.OBJECT_TYPE_DEFINITION && opB.fields);
  ```

  These shapes could be shared, though keeping the two test fixtures explicit may be clearer.

## Spec

No spec available.

**Summary:** Standards: 1 judgement-call finding (Duplicated Code; low). Spec: 0 findings (no spec available).
