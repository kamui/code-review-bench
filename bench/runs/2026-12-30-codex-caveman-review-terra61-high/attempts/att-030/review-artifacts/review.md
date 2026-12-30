L649: 🔴 bug: `naturalCompare` treats distinct long numeric argument names as equal, so reordering them falsely reports a conflict. Sort argument names with a deterministic lexical tie-breaker.
