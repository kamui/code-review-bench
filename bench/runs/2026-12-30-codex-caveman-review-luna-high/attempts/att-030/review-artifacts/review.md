L246: 🟡 risk: an `Exists` error falls through to `ZAddNX`, recreating an orphan index member when the value may still be absent. Return on errors and re-add only when `exists > 0`.
L250: 🟡 risk: a failed `ZAddNX` after successful `ZRem` leaves a concurrently recreated entry permanently unindexed. Return the repair error so the listing can report failure.
