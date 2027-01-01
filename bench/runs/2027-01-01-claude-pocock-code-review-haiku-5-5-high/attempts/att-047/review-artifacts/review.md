# Code review: `main...review-head` (d9cf69d74a2)

Fixed point: `main` (6bb42350227f0a714f4730165e7ba622c69bd99e). Head: `review-head` (d9cf69d74a25a209e79c7061ff86a14ab4b4b634).
Commits: `d9cf69d74a2 scheduler: replace pkg/apis/core/validation dependency with local const`.
Diff: 2 files, +7 / -7 (`pkg/scheduler/.import-restrictions`, `pkg/scheduler/schedule_one.go`). No untracked files.
Spec source: the PR's stated intent in the review packet and the commit message body. No originating issue text was included in the packet.

## Standards

No documented-standard violations. `CONTRIBUTING.md` and `staging/README.md` contain no code-writing rules applicable to `pkg/scheduler`. The removed `.import-restrictions` allowance is consistent with the file's final forbid rule. Import enforcement is left to tooling.

1. **Duplicated Code (judgement call, low).** `pkg/scheduler/schedule_one.go:58-61`
   ```go
   // noteLengthLimit is a local copy of NoteLengthLimit in k8s.io/kubernetes/pkg/apis/core/validation, ...
   noteLengthLimit = 1024
   ```
   The value `1024` now lives in two packages: `pkg/apis/core/validation/events.go:37` and here. The comment records the source and argues the limit will not shrink. If the API limit changes, the scheduler silently diverges. No repo standard endorses the duplication, so the smell is not suppressed. This is the cost of the decoupling the commit makes.

2. **Constant declared far from its only consumer (judgement call, nit).** `pkg/scheduler/schedule_one.go:61`
   `noteLengthLimit` sits in the package-level const block beside `minFeasibleNodesPercentageToFind`. Its only use is in `truncateMessage` (around lines 851-858). Moving it next to that function would keep the API-copy comment with its only user. This is a cohesion observation, not a rule.

Checked, no smell found: Mysterious Name (the shadowing `max` local was correctly dropped), Primitive Obsession (untyped `int` const matches the original), Speculative Generality, Shotgun Surgery (both files change as one logical edit), Feature Envy, Data Clumps, Message Chains, Middle Man, Refused Bequest, Repeated Switches, Divergent Change.

## Spec

No findings.

- (a) Missing or partial requirements: none. R1 (the `k8s.io/kubernetes/pkg/apis/core/validation` import is removed and replaced by a local constant) is implemented. R2 (the import-restriction rule is updated) is implemented. No remaining import of the validation package in `pkg/scheduler`; only comment references remain.
- (b) Behaviour not asked for: nothing material. The `max` local was removed as a necessary consequence of the swap.
- (c) Implemented but wrong: none. The local value `1024` matches `NoteLengthLimit` in `pkg/apis/core/validation/events.go:37`. Truncation behaviour is unchanged.

## Summary

- Standards: 2 findings (0 hard violations; 1 judgement call at low severity, 1 nit). Worst within axis: Duplicated Code at `pkg/scheduler/schedule_one.go:58-61`.
- Spec: 0 findings. No worst issue within axis.
