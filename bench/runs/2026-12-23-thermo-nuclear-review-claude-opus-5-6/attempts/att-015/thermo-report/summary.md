# Thermo-nuclear review: kubernetes/kubernetes#141463

Range: `6bb42350227f..d9cf69d74a25` (`pkg/scheduler/schedule_one.go`, `pkg/scheduler/.import-restrictions`)

No actionable findings.

## What was checked

- **Constant value.** The local `noteLengthLimit` (1024, `pkg/scheduler/schedule_one.go:61`) equals `NoteLengthLimit` in `pkg/apis/core/validation/events.go:37`. That limit is what the API server applies to the event message for the strict `events.k8s.io/v1` path (`events.go:183`). Both are byte lengths compared with `len`, so the boundary behaviour is unchanged.
- **Truncation logic.** `truncateMessage` keeps the same comparison, slice bound and suffix. Removing the local `max` variable has no effect other than no longer shadowing the builtin. Its only production caller is the `FailedScheduling` event in `handleSchedulingFailure`.
- **Import restrictions.** No Go file under `pkg/scheduler`, tests included, still imports `pkg/apis/core/validation`, so removing the allow rule is consistent. `import-boss` passes on `./pkg/scheduler/...` and `./cmd/kube-scheduler/...`.
- **Lost init side effects.** The change drops 17 packages from the kube-scheduler binary's dependency graph. One of them, `pkg/apis/core/v1`, registers defaulting, conversion and validation functions into the shared `k8s.io/api/core/v1` `SchemeBuilder` from `init`. A probe linked into base and head kube-scheduler binaries showed the builder going from 5 functions to 1. Pod defaulting, the `spec.nodeName` field-label conversion and the known-type counts were identical in both the client-go scheme and the scheduler config scheme, so those registrations were not in effect in either scheme before the change.
- **Command line.** `kube-scheduler --help` output is identical between base and head.

## Commands run

- `go build ./cmd/kube-scheduler`: passed.
- `go vet ./pkg/scheduler`: passed.
- All 91 top-level tests in the `pkg/scheduler` root package: passed.
- `go test ./cmd/kube-scheduler/...`: passed.

Not run: tests in `pkg/scheduler` subpackages, integration tests and the full Kubernetes suite.
