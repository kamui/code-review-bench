## Standards

**Standards review: `src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, head `efdbbcfa`**

**Hard standard violations**

- `.github/CONTRIBUTING.md`, Coding Style: "Avd abbr wrds." (avoid abbreviated words). The change adds abbreviated identifiers:
  - L639: `const args = /* c8 ignore next */ fieldNode.arguments ?? [];`
  - L641: `const inputObjectWithArgs: ObjectValueNode = {`
  - L643: `fields: args.map((argNode) => ({`

  `args` and `argNode` abbreviate "arguments" and "argument", and `inputObjectWithArgs` embeds "Args". The removed code used `arguments1`/`argument1`, so the change reintroduces the abbreviations it had just removed. The rule is terse, so this is a documented breach but a light one.

No other documented-standard breaches found. Indentation, quotes, semicolons, trailing commas, ES6 syntax and line length (all added lines are well under 80) look compliant. Prettier and ESLint cover the formatting items, which were skipped.

**Judgement-call smells**

- **Mysterious Name / murky design:** L641 `const inputObjectWithArgs: ObjectValueNode = {`, with L642–648 building a synthetic `ObjectValueNode` from the field's arguments. The object is not an input object; it is a pseudo-value created only so it can be passed to `sortValueNode(ValueNode)` and `print`. That is why no honest name comes easily. An `ArgumentNode` and an `ObjectFieldNode` have the same `name`/`value` shape, so the conversion is purely to satisfy the helper's signature. The simpler design is to sort the argument list directly, or to expose a helper that sorts a field list, rather than fabricating an AST node.
- **Mysterious Name (minor):** L637 `function stringifyArguments(fieldNode: FieldNode): string`. The name reads as "stringify the raw arguments", but the function returns the printed, key-sorted form of a synthetic object. A name such as `canonicalArgumentsKey` would say what the string is for.

Smells checked and not found in the diff: Duplicated Code (only one new hunk), Feature Envy, Primitive Obsession (serialised string for equality at L591 is a reasonable canonical key), Repeated Switches, Shotgun Surgery, Divergent Change (file was already large), Speculative Generality, Message Chains, Middle Man, Refused Bequest.

## Spec

No spec available. The review packet supplies no originating issue text, no explicit PR requirements, and no matching local spec; the commit title is a summary derived from the code and is not a spec. The Spec reviewer was skipped.

## Summary

Standards: 3 findings (1 hard documented-standard breach, 2 judgement-call smells). Worst within Standards: the abbreviated identifiers at L639–L643 (hard breach of the documented "avoid abbreviated words" rule, light in severity). Spec: skipped, no spec available.
