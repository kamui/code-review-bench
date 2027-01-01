Correct. Focused validation tests pass (521).

L591: ❓ q: dup arg names now compared as full list. Old `sameArguments` treated `[a:1, a:1]` as equal to `[a:1, b:2]`. Intended? Only invalid docs (`UniqueArgumentNames` already flags) change, but they now get an extra `differing arguments` conflict.

L637-649: 🔵 nit: fields without args now always build + `print` a node per pair. Old `sameArguments` short-circuited on empty arrays. Return early when both arg lists empty.
