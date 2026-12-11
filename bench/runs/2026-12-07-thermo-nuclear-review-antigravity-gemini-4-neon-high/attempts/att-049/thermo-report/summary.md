# Thermo Nuclear Review: kubernetes/kubernetes#141463

**Revision range:** `6bb42350227f0a714f4730165e7ba622c69bd99e..d9cf69d74a25a209e79c7061ff86a14ab4b4b634` (`main...review-head`)

## Verdict

No actionable findings.

## Scope & Verification Summary

The PR modifies two files to remove `pkg/scheduler`'s dependency on `k8s.io/kubernetes/pkg/apis/core/validation`:

1. **`pkg/scheduler/schedule_one.go`**:
   - Removes the `k8s.io/kubernetes/pkg/apis/core/validation` import.
   - Adds an unexported constant `noteLengthLimit = 1024` matching `validation.NoteLengthLimit = 1024` in `pkg/apis/core/validation/events.go:37` (both untyped integer constants with value `1024`).
   - Updates `truncateMessage` to use `noteLengthLimit` directly instead of `max := validation.NoteLengthLimit`, preserving identical truncation behavior and length boundary semantics.
   - Because Kubernetes API validation guarantees that `events.k8s.io/v1` `Event.Note` length limits (1024 bytes, matching `len(event.Message) > NoteLengthLimit`) will not be lowered below an already-released value, keeping a local constant of `1024` remains safe even if the server-side limit were ever increased in the future.

2. **`pkg/scheduler/.import-restrictions`**:
   - Removes the allowlist entry for `^k8s[.]io/kubernetes/pkg/apis/core/validation$`, causing the catch-all `^k8s[.]io/kubernetes` forbid rule to block any future imports of `pkg/apis/core/validation` under `pkg/scheduler/...`.
   - Repository-wide search under `pkg/scheduler/` confirms zero remaining code or test imports of `pkg/apis/core/validation` (only four comments remain).

### Checks Performed

- **Import restriction verification:** Ran `go run ./cmd/import-boss -v 2 ./pkg/scheduler/...` across all 147 packages (including test packages); passed with exit code 0.
- **Transitive `init()` side-effect audit:** Computed the 16 transitive dependencies dropped from `pkg/scheduler` and `cmd/kube-scheduler` by removing `pkg/apis/core/validation`. Only `k8s.io/kubernetes/pkg/apis/core/v1` defines `init()` functions (registering defaulting, conversion, and declarative validation hooks onto `k8s.io/api/core/v1.SchemeBuilder`). Audited all `runtime.Scheme` and `k8s.io/client-go/kubernetes/scheme` usages across `pkg/scheduler/...` and `cmd/kube-scheduler/...`; neither relies on internal `core/v1` defaulting, conversion, or validation on `client-go/kubernetes/scheme.Scheme` (which is only used for `EventBroadcaster.NewRecorder` object kind lookups and `genericapifilters` HTTP auth error codecs).
- **Focused test verification:**
  - `go test -count=1 ./cmd/kube-scheduler/...` passed.
  - `go test -v -count=1 -timeout=60s -run 'TestSchedulerScheduleOne|TestHandleSchedulingFailure' ./pkg/scheduler` passed.
- **Security, feature-gate, and devex audit:** No exported symbols changed, no feature gates affected, no build/developer workflow regressions introduced.
