# Thermo Nuclear Review: kubernetes/kubernetes#141463

Range audited: `6bb42350227f0a714f4730165e7ba622c69bd99e..d9cf69d74a25a209e79c7061ff86a14ab4b4b634` (`main...review-head`)

## Verdict

No actionable findings.

## Audit Summary

The PR replaces the sole use of `k8s.io/kubernetes/pkg/apis/core/validation` in `pkg/scheduler/schedule_one.go` (`validation.NoteLengthLimit`) with a local unexported constant `noteLengthLimit = 1024`, and removes the corresponding allowlist entry from `pkg/scheduler/.import-restrictions`.

### Verification Performed

1. **Semantic Equivalence & API Limit Consistency**
   - Verified `pkg/apis/core/validation/events.go:37` defines `NoteLengthLimit = 1024`, enforced in `legacyValidateEvent` (`len(event.Message) > NoteLengthLimit`) via `pkg/registry/core/event/strategy.go:64`.
   - Verified `pkg/scheduler/schedule_one.go:61` defines `noteLengthLimit = 1024` (untyped integer constant) and `truncateMessage` (`pkg/scheduler/schedule_one.go:852-858`) produces identical output and bounds behavior (`len(message) <= 1024` returns unchanged; otherwise `message[:1020] + " ..."`).
   - Because Kubernetes API validation limits are not tightened below already-released values, a local constant of `1024` remains valid even if `NoteLengthLimit` were ever increased in the future.

2. **Import Restrictions Coverage**
   - Searched all files under `pkg/scheduler/` (including subpackages and tests) and confirmed no remaining imports of `k8s.io/kubernetes/pkg/apis/core/validation`.
   - Ran `go run ./cmd/import-boss ./pkg/scheduler/...` — exited 0 with no violations.

3. **Transitive Dependency & `init()` Side-Effect Audit**
   - Compared `go list` dependency closures of `./pkg/apis/core/validation` against `./pkg/scheduler` and `./cmd/kube-scheduler`, identifying 16 dropped transitive packages.
   - Inspected all 16 dropped packages for `init()` functions. Only `k8s.io/kubernetes/pkg/apis/core/v1` defines `init()` functions (`register.go`, `zz_generated.conversion.go`, `zz_generated.validations.go`), which register `core/v1` defaulters, internal conversions, and validations onto `k8s.io/api/core/v1.SchemeBuilder`.
   - Traced all scheme usage in `pkg/scheduler/` and `cmd/kube-scheduler/`:
     - `pkg/scheduler/apis/config/scheme` only registers `kubescheduler.config.k8s.io` schemes, not `core/v1`.
     - `client-go` typed clients use `scheme.Codecs.WithoutConversion()`, which performs neither conversion nor defaulting.
     - `cmd/kube-scheduler` uses `k8s.io/client-go/kubernetes/scheme` only for `genericapifilters` error encoding and `EventBroadcaster.NewRecorder(scheme.Scheme, ...)`, neither of which relies on `pkg/apis/core/v1` registrations.

4. **Build, Tests, DevEx, and Feature Gates**
   - Ran `go build ./pkg/scheduler/... ./cmd/kube-scheduler/...` — succeeded.
   - Ran `go test -v -run 'TestSchedulerScheduleOne' ./pkg/scheduler` — passed.
   - Ran `go test ./cmd/kube-scheduler/...` — passed.
   - No devex regressions, no feature-gate changes or leaks, and no security regressions introduced by the diff.
