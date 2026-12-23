# Thermo nuclear review: kubernetes/kubernetes#141463

Range: `6bb42350227f0a714f4730165e7ba622c69bd99e..d9cf69d74a25a209e79c7061ff86a14ab4b4b634`

No actionable findings.

## What changed

`pkg/scheduler/schedule_one.go` stops importing `k8s.io/kubernetes/pkg/apis/core/validation` and uses a package-local `noteLengthLimit = 1024` in `truncateMessage`. `pkg/scheduler/.import-restrictions` drops the matching allow rule.

## What was traced

- **Value and behaviour.** `validation.NoteLengthLimit` is 1024 (`pkg/apis/core/validation/events.go:37`), the same as the local copy. The API server rejects an event only when `len(event.Message) > NoteLengthLimit` (`events.go:183`), and `truncateMessage` still returns at most 1024 bytes. Its only production caller is the `FailedScheduling` event in `handleSchedulingFailure` (`schedule_one.go:838`); the pod condition still gets the untruncated message, as before.
- **Drift.** The two constants are no longer linked by the compiler. Raising the API limit would only make the scheduler truncate earlier than necessary. Lowering it would cause rejected events, but would also break already released schedulers and other clients. The new comment states this reasoning, and the commit message says the copy is intentional.
- **Import restrictions.** No Go file under `pkg/scheduler` or `cmd/kube-scheduler`, tests included, still imports the validation package directly. With the rule removed, the package falls under the existing catch-all that forbids other `k8s.io/kubernetes` imports.
- **Lost side effects.** The `kube-scheduler` dependency closure no longer contains `pkg/apis/core/validation` or `pkg/apis/core/v1`, among others. The latter's `init` functions register defaulting, conversion and validation functions on the shared `k8s.io/api/core/v1` `SchemeBuilder`, so this was checked for a hidden dependency. A probe linked against `cmd/kube-scheduler/app` gave the same client-go scheme results at base and head: no Pod `restartPolicy` or `dnsPolicy` defaulting in either, and 740 known types in both. The scheduler's own configuration scheme does not use that builder.
- **Security, feature gates and developer workflow.** No feature-gate check, trust boundary, flag, environment variable or build step is changed.

## Checks run

- `go test ./pkg/scheduler`: passed.
- `go test ./cmd/kube-scheduler/... ./pkg/scheduler/profile`: passed.
- `go vet ./pkg/scheduler`: passed.
- `gofmt -l pkg/scheduler/schedule_one.go`: clean.
- `import-boss` on `./pkg/scheduler/... ./cmd/kube-scheduler/...`: passed.

Integration tests, the other `pkg/scheduler` subpackage tests and a workspace-wide `import-boss` run were not executed.
