## Standards

No documented standards violations or baseline smells found. The scheduler no longer imports core validation, and its import rules now prohibit that dependency. The comment on `noteLengthLimit` explains why the scheduler keeps a local copy.

## Spec

No missing requirements, scope creep, or implementation errors found against the intent stated in commit `d9cf69d74a2`. The local constant matches the API validator’s 1,024-byte limit and preserves truncation behavior.

Focused scheduler tests and a temporary overlay test covering the truncation boundary passed with `-vet=off`. The initial run with vet enabled timed out.

**Summary** — Standards 0 findings · Spec 0 findings
