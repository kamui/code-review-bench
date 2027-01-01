Arg comparison rewrite looks correct. Focused rule tests pass (46/46).

L637: 🔵 nit: `stringifyArguments` sorts and prints both arg lists on every field-pair compare. Old `sameArguments` returned early on count mismatch. Check `args.length` before building strings.

L591: ❓ q: duplicate arg names now compare as differing: `[a:1,a:1]` vs `[a:1,b:2]` → conflict. Old `sameArguments` said equal. Intended? Only invalid docs (`UniqueArgumentNames` covers them), so likely fine.
