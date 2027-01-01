## Standards

No findings.

- `pkg/scheduler/.import-restrictions`: the removed `pkg/apis/core/validation` allow-rule matches the removed import in `schedule_one.go`; no other file under `pkg/scheduler/` imports that package.
- `pkg/.import-restrictions`: the change adds no import that the parent rules forbid.
- `CONTRIBUTING.md`: contains no coding or dependency rules that apply to this diff.
- Baseline smells: the local `noteLengthLimit` duplicates a value, but the import-restriction rule forces the copy, so the duplication is suppressed by the repo's documented dependency rule. The rename `max` → `noteLengthLimit` is clear. No Feature Envy, Message Chains, or Middle Man in `truncateMessage`.
- Optional observation, not a finding: the new constant sits in the scheduling tuning `const` block while its only user is `truncateMessage`. This is a placement preference with no documented standard behind it.

## Spec

No findings.

- (a) Missing or partial: none. `pkg/scheduler/schedule_one.go` drops the `pkg/apis/core/validation` import and defines `noteLengthLimit = 1024`. `pkg/scheduler/.import-restrictions` drops the matching allow rule.
- (b) Scope creep: none. The only other change is the `truncateMessage` doc comment, which now names the local constant.
- (c) Implemented but wrong: none. On `main`, `pkg/apis/core/validation/events.go:37` defines `NoteLengthLimit = 1024`, so the value matches. Truncation behaviour is unchanged.

## Summary

Standards: 0 findings (worst: none). Spec: 0 findings (worst: none). Verdict: not applicable.
