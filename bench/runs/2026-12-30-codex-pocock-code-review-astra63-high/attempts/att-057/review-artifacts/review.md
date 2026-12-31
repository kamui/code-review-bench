## Standards

No documented standards violations or baseline code smells found. The scheduler no longer imports `pkg/apis/core/validation`, so removing its exception from `pkg/scheduler/.import-restrictions` is consistent with the allowlist.

## Spec

The packet included no originating issue text. I used the goal stated in commit `d9cf69d74a2` to replace the scheduler’s core validation dependency with a local constant.

No missing requirements, scope creep, or implementation errors found. The local constant at `pkg/scheduler/schedule_one.go:61` matches the 1,024-byte API limit at `pkg/apis/core/validation/events.go:37`. The truncation threshold and suffix are unchanged. I verified this by source inspection without running Go tests.

**Summary** — Standards 0 findings · Spec 0 findings
