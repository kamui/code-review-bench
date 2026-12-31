# Code review: `main...review-head` (d9cf69d74a2)

## Standards

No documented-standard violations. One optional judgement call.

- Removing the `pkg/apis/core/validation` rule from `pkg/scheduler/.import-restrictions` follows the file's own header, "Allow only specific k8s.io/kubernetes dependencies currently used". Nothing under `pkg/scheduler`, tests included, imports the package any more, and the final catch-all rule now forbids it.
- `go vet ./pkg/scheduler` and `import-boss ./pkg/scheduler/...` both pass. golangci-lint was not run.

### Finding

**Possible Duplicated Code: `pkg/scheduler/schedule_one.go:58-61`** (judgement call, very low severity)

```go
	// noteLengthLimit is a local copy of NoteLengthLimit in k8s.io/kubernetes/pkg/apis/core/validation, which the API
	// server enforces on notes the scheduler records. A local copy is safe because API validation limits will never
	// become lower than an already released version.
	noteLengthLimit = 1024
```

The value duplicates `NoteLengthLimit = 1024` at `pkg/apis/core/validation/events.go:37`, and nothing links the two. If the API limit were raised, the scheduler would keep truncating at 1024, which is harmless. Only a lowered limit would cause rejected events, and the comment explains why that isn't expected. The duplication is deliberate, documented, and the direct result of narrowing the import restrictions.

Suggested fix: none needed for this change. A shared exported constant in a staging module would remove the copy, but that is a larger API-surface decision.

### Observation

**Commit message of d9cf69d74a2** (observation, not a standards violation): the message ends with leftover conflict text, `# Conflicts:` / `#	pkg/scheduler/schedule_one.go`. None of the in-repo standards sources covers commit messages. It is worth amending before merge.

## Spec

Spec used: the stated intent in the PR packet and the commit message. No originating issue text was available.

No findings.

- **Missing or partial:** none. The packet asks that the change "replaces the scheduler core-validation import with a local constant and updates its import restrictions", and both are done.
- **Scope creep:** none. The only other edits drop the local `max` variable in `truncateMessage` and update its doc comment. Behaviour is unchanged.
- **Implemented but wrong:** none.
  - "only uses k8s.io/kubernetes/pkg/apis/core/validation for NoteLengthLimit" is true: `main` had one import and one use under `pkg/scheduler`.
  - The value matches, and both sides compare byte length with `len()`.
  - "a local copy remains safe even if stale" holds if the API limit is never lowered. The code comment states that assumption, but nothing enforces it.

`go build ./pkg/scheduler/...` and a focused `go test ./pkg/scheduler/` run pass. No test is dedicated to the 1024-byte boundary, which was already the case before this change.

### Observations

**`pkg/scheduler/schedule_one.go:839`** (observation, pre-existing, not caused by this change): the truncated `msg` is passed to `Eventf` as the format string, and the recorder runs `fmt.Sprintf(note, args...)` on it (`staging/src/k8s.io/client-go/tools/events/event_recorder.go:74`). A literal `%` in a message could therefore expand it past 1024 bytes after truncation. The diff does not touch this line.

**Transitive dependency** (observation, not a gap against the spec): `pkg/apis/core/validation` is no longer in the non-test dependency graph of `./pkg/scheduler/...`, but the test graph still pulls it in transitively. The spec only claims removal of the scheduler's own dependency, so this matters only for the later move to staging.

## Summary

Standards: 1 finding, the worst being the deliberate, documented duplicate constant (very low severity, no fix needed). Spec: 0 findings.
