## Standards

No documented standards violations or baseline code smells found. The scheduler removes its only direct import of `pkg/apis/core/validation` and the matching exception in `pkg/scheduler/.import-restrictions`. The comment beside `noteLengthLimit` identifies the original constant and explains why a local copy is safe.

## Spec

No discrepancies found against the intent stated in commit `d9cf69d74a2`. The local constant matches the API validator’s 1,024-byte limit. Focused scheduling failure tests passed. A temporary Go test overlay also confirmed that messages up to 1,024 bytes pass through unchanged and longer messages retain the existing `" ..."` suffix within the limit.

**Summary** — Standards 0 findings · Spec 0 findings.
