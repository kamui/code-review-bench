# Code review: `main...review-head`

One commit (`efdbbcfa`, "OverlappingFieldsCanBeMergedRule: simplify argument comparison"), one file, +15/−27.

The commit message references no issue, so the Spec axis was checked against that title alone, read as "simplify the comparison and keep its behaviour".

## Standards

No violations of documented standards were found. There is one baseline smell, which is a judgement call.

### Possible Mysterious Name: `inputObjectWithArgs` (judgement call)

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 641–649

```ts
const inputObjectWithArgs: ObjectValueNode = {
  kind: Kind.OBJECT,
  fields: args.map((argNode) => ({ /* OBJECT_FIELD from argNode.name and argNode.value */ })),
};
return print(sortValueNode(inputObjectWithArgs));
```

- **Why it matters:** the name reads like an input object that *has* arguments. It is actually a synthetic object value built *from* the field's arguments, so that `sortValueNode` and `print` can produce an order-independent key. Nothing in the code says so.
- **Suggested fix:** rename it to something like `argumentsAsObjectValue`, or add a comment such as "Wrap the arguments in a synthetic object value so sorting and printing ignore their order."

## Spec

Nothing is missing and there is no scope creep. The comparison is simpler, but its behaviour and cost are not fully preserved. Both findings are measured against the spec line "OverlappingFieldsCanBeMergedRule: **simplify** argument comparison".

### 1. Validation is much slower for repeated fields (medium)

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 591 and 637–650

- **Cause:** the old code rejected different argument counts immediately and printed nothing for fields without arguments. The new code builds a synthetic AST object for each side of every compared pair, then sorts and prints it. That includes fields with no arguments, where it ends up comparing `{}` with `{}`.
- **Why it matters:** this rule compares fields pairwise, so the cost grows with the square of the number of repeated fields. A client can send such a query cheaply.
- **Measured:** only this rule was run, on a query repeating one field 1000 times, using Babel-transpiled copies of both revisions. These are single timings, so treat the ratios as indicative. A second run gave similar figures, shown here.

  | Repeated field | `main` | `review-head` | Slowdown |
  |---|---|---|---|
  | `f` | 73 ms | 2.7 s | about 37× |
  | `f(a: 1)` | 3.4 s | 11.6 s | about 3.4× |
  | `f(a: 1, b: 2, o: 3)` | 10.3 s | 27.6 s | about 2.7× |

- **Suggested fix:** return early before stringifying, since unequal argument counts mean the arguments differ and two empty lists mean they match. This should remove the extra cost for fields without arguments. For fields with arguments, cache the string per `FieldNode` (for example in a `WeakMap`), or go back to comparing value by value.

### 2. Results change for documents with duplicate argument names (low)

`src/validation/rules/OverlappingFieldsCanBeMergedRule.ts`, lines 591 and 637–650

The old code matched each argument to the first one with the same name. The new code compares the whole sorted list. Results from this rule alone:

| Query | `main` | `review-head` |
|---|---|---|
| `{ f(a: 1, a: 1) f(a: 1, a: 2) }` | no conflict | conflict |
| `{ f(a: 1, a: 2) f(a: 1, a: 2) }` | conflict | no conflict |

- **Why it matters:** error output differs for these documents. `UniqueArgumentNamesRule` already rejects them, and the new results are arguably more correct.
- **Suggested fix:** none needed unless exact error output for invalid documents matters.

### Otherwise equivalent

- Argument order and input object field order are still ignored.
- A brute-force check of 7,812 short names found no two different names that `naturalCompare` treats as equal.
- Names with digit runs too long for exact number precision, such as `a10000000000000000000` and `a10000000000000000001`, do tie. Reordering them now gives a false conflict where `main` gave none. This is too contrived to act on, so it is not counted below.

The existing tests for this rule and for `sortValueNode` pass (48 tests). None of them cover either Spec finding.

---

**Summary:** Standards: 1 finding (worst: the unclear name `inputObjectWithArgs`, a judgement call). Spec: 2 findings (worst: the slowdown on repeated fields, medium).
