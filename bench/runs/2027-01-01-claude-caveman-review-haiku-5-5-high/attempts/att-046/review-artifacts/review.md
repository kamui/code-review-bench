Logic matches old `sameArguments`/`stringifyValue`: sorted, name-keyed, order-insensitive. Focused tests pass (`OverlappingFieldsCanBeMergedRule-test.ts`, 46).

L591: 🔵 nit: `stringifyArguments` runs on both fields for every same-name pair, even when both have no args or arg counts differ. Old `sameArguments` returned early. Compare `arguments` lengths before stringifying.
