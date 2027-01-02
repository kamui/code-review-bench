# Code review: `main...review-head` (kubernetes/kubernetes#141463)

Fixed point: `main` (merge-base `6bb42350227`). Head: `review-head` (`d9cf69d74a2`).
Commits: `d9cf69d74a2 scheduler: replace pkg/apis/core/validation dependency with local const`.
Diff: `pkg/scheduler/.import-restrictions` (-2), `pkg/scheduler/schedule_one.go` (+7/-7). No untracked files.
Spec source: PR intent statement from the review packet ("replaces the scheduler core-validation import with a local constant and updates its import restrictions"). No originating issue text was included in the packet.
Standards sources: `CONTRIBUTING.md` (no code-style rules) and `pkg/scheduler/.import-restrictions`, plus the smell baseline.

## Standards

1. **Judgement call: Duplicated Code (cross-package copy of a constant)**
   `pkg/scheduler/schedule_one.go:58-61`
   ```go
   // noteLengthLimit is a local copy of NoteLengthLimit in k8s.io/kubernetes/pkg/apis/core/validation, which the API
   // server enforces on notes the scheduler records. A local copy is safe because API validation limits will never
   // become lower than an already released version.
   noteLengthLimit = 1024
   ```
   The value `1024` now exists in two packages (`pkg/apis/core/validation/events.go:37` and this new const), so they can drift apart. The comment records the copy and its rationale, so this is a deliberate decoupling, not a breach of a documented standard.

No hard violations of documented standards. No other baseline smells found (Mysterious Name, Primitive Obsession, Speculative Generality, Middle Man, Message Chains, Feature Envy, Data Clumps, Repeated Switches, Refused Bequest, Divergent Change and Shotgun Surgery were checked and are not present in this two-file change).

**Standards summary:** 1 finding (0 hard violations, 1 judgement call). Worst within axis: Duplicated Code judgement call at `pkg/scheduler/schedule_one.go:58`.

## Spec

No findings.

- Scheduler no longer imports `k8s.io/kubernetes/pkg/apis/core/validation`: the import is removed at `pkg/scheduler/schedule_one.go:39`, and no Go file under `pkg/scheduler` imports it (remaining references are comments only).
- Local constant replaces the import: `noteLengthLimit = 1024` at `pkg/scheduler/schedule_one.go:61`; matches `validation.NoteLengthLimit = 1024` on `main`.
- Import restrictions updated: the `^k8s[.]io/kubernetes/pkg/apis/core/validation$` allowance is removed from `pkg/scheduler/.import-restrictions`; the rest of the file is untouched.
- Truncation behaviour unchanged: `truncateMessage` keeps the same `<=` guard, `" ..."` suffix and cut point; only the source of the limit changed.
- No scope creep: the diff touches only the intended locations.

**Spec summary:** 0 findings. No worst issue.

## Summary

Standards: 1 finding (0 hard, 1 judgement call). Spec: 0 findings.
