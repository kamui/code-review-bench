# Thermo-nuclear review: kubernetes/kubernetes#141463

Range: `6bb42350227f0a714f4730165e7ba622c69bd99e..d9cf69d74a25a209e79c7061ff86a14ab4b4b634` (2 files)

No actionable findings.

I found no bug, breaking change, security issue, devex regression or feature-gate leak introduced by this change.

## What was checked

**The copied value.** `noteLengthLimit = 1024` (`pkg/scheduler/schedule_one.go:61`) matches `NoteLengthLimit = 1024` (`pkg/apis/core/validation/events.go:37`), which event validation enforces on `message` (`events.go:183`). `truncateMessage` does the same comparison and slicing as before.

**The import restriction.** No Go file under `pkg/scheduler` or `cmd/kube-scheduler` still imports `pkg/apis/core/validation`; the remaining mentions are comments. Removing the allow rule therefore breaks no existing import. `import-boss` passes on `./pkg/scheduler/...`.

**Side effects of dropping the import.** This goes further than the diff suggests. `pkg/apis/core/validation` is no longer anywhere in the dependency graph of `cmd/kube-scheduler`, and neither are some packages it pulled in, including `pkg/apis/core/v1`. That package's `init()` functions register core/v1 defaulting, conversion and validation functions on the `k8s.io/api/core/v1` scheme builder, so the scheduler binary no longer makes those registrations.

I found nothing in the scheduler that uses them. The `Default` and `Convert` calls I found in `pkg/scheduler` and `cmd/kube-scheduler` work on the scheduler's own configuration types. The other matches in the dependency search were in `k8s.io/apiserver`, and I saw no path in the scheduler that depends on core/v1 registrations there. That part rests on a text search and reading the matches, not on a runtime trace. `cmd/kubelet`, which also imports the root scheduler package (through `pkg/kubelet/lifecycle`), still has both `validation` and `core/v1` in its dependencies.

**Feature gates.** `pkg/features` is still in the scheduler's dependencies, and I saw no feature-gate registration in the dropped packages.

## Commands run

All passed, and the clone was left clean.

- `go test ./pkg/scheduler`
- `go test ./cmd/kube-scheduler/...`
- `go vet ./pkg/scheduler ./cmd/kube-scheduler/...`
- `go run ./cmd/import-boss ./pkg/scheduler/...`
- `gofmt -l pkg/scheduler/schedule_one.go`

Not run: scheduler integration tests, other `pkg/scheduler` subpackage tests, and the whole-workspace `import-boss` check.

## Not a finding

The commit message of `d9cf69d74a2` still ends with a leftover `# Conflicts:` block listing `pkg/scheduler/schedule_one.go`. It has no effect on the code, but you may want to remove it before merge.
