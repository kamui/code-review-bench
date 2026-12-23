# Thermo Nuclear Review: kubernetes/kubernetes#141463

Range: `6bb42350227f0a714f4730165e7ba622c69bd99e..d9cf69d74a25a209e79c7061ff86a14ab4b4b634`

No actionable findings.

## What changed

`pkg/scheduler/schedule_one.go` stops importing `k8s.io/kubernetes/pkg/apis/core/validation` and uses a package-local `noteLengthLimit = 1024` in `truncateMessage`. `pkg/scheduler/.import-restrictions` drops the matching allow rule, so the import is now forbidden.

## What was traced

- **Value and truncation behaviour.** The local constant equals `validation.NoteLengthLimit` (1024, `pkg/apis/core/validation/events.go:37`). The API server compares it with `len(event.Message)` in bytes, as `truncateMessage` does. The comparison, suffix and slice bound are unchanged, so output is identical for every input. The only production caller is `handleSchedulingFailure`.
- **Drift.** If the API limit were raised, the scheduler would only truncate earlier than necessary. A lowered limit would cause rejected events, but tightening released validation is not something the API does, and the new comment records that assumption.
- **Import restrictions.** No Go file under `pkg/scheduler`, tests included, still imports the removed package; the remaining textual references are comments. `import-boss` on `./pkg/scheduler/...` exits 0.
- **Lost transitive dependencies.** Comparing base and head dependency graphs shows that `kube-scheduler` no longer links `pkg/apis/core/v1`, `pkg/capabilities`, `pkg/fieldpath` and others. `pkg/apis/core/v1` matters because its `init()` functions append defaulting, conversion and validation registration to the shared `corev1.SchemeBuilder`. The scheduler test binaries still link it, so tests alone would not expose a difference. A probe linking `cmd/kube-scheduler/app` was run against both revisions: Pod decoding, defaulting through the client-go and scheduler schemes, and Pod field-label conversion gave identical output. Neither revision applied core defaults, so no behaviour was lost.
- **Security, feature gates and developer workflow.** No gate, permission, configuration, flag or build step changes.

## Checks run

- Focused `go test ./pkg/scheduler` (scheduling-cycle, failure-handling, volume-binding and pod-update tests): passed.
- `import-boss` for `./pkg/scheduler/...`: passed.
- `gofmt -l` on the changed Go file: clean.

Not run: the full Kubernetes suite and the scheduler integration tests. No existing unit test directly asserts `truncateMessage` output at the 1024-byte boundary; its equivalence was established by reading the code.
