# Thermo-nuclear review: kubernetes/kubernetes#141463

Range: `6bb42350227f0a714f4730165e7ba622c69bd99e..d9cf69d74a25a209e79c7061ff86a14ab4b4b634` (2 files, +7/-7).

No actionable findings.

The local constant keeps the scheduler's behaviour the same, and the removed import rule is no longer needed. I found no bug, break, security issue, developer-experience regression or feature-gate leak.

## What I checked

**The constant and truncation**
- `noteLengthLimit = 1024` (`pkg/scheduler/schedule_one.go:61`) matches `NoteLengthLimit = 1024` (`pkg/apis/core/validation/events.go:37`).
- `truncateMessage` (`schedule_one.go:851-858`) has the same boundary and suffix handling as before. Its one production caller is `handleSchedulingFailure`.
- The new comment says API validation enforces this limit on the scheduler's notes. `legacyValidateEvent` does check `len(event.Message) > NoteLengthLimit` for events that set `EventTime`.

**Import restrictions**
- No file under `pkg/scheduler`, tests included, still imports `pkg/apis/core/validation`. The only matches left are comments.
- `go run ./cmd/import-boss ./pkg/scheduler/...` exits 0.

**Side effect of the smaller dependency graph**
- `kube-scheduler` now links 17 fewer packages. One of them, `pkg/apis/core/v1`, has `init()` functions that add core/v1 defaulting, conversion and validation functions to the `k8s.io/api/core/v1` scheme builder.
- I searched the sources linked into the binary for scheme defaulting and conversion calls. The scheduler's own `Default` and `Convert` calls work on its component-config scheme, and I found no production path that relies on the core/v1 registrations.
- Three test binaries also stop linking that package: `pkg/scheduler`, `cmd/kube-scheduler/app` and `cmd/kube-scheduler/app/options`. All three pass in full.

## Commands run

| Command | Result |
| --- | --- |
| `go vet ./pkg/scheduler` | pass |
| `gofmt -l pkg/scheduler/schedule_one.go` | clean |
| `go run ./cmd/import-boss ./pkg/scheduler/...` | pass |
| `go test ./pkg/scheduler` with `-run` on four truncation, scheduling and pod-update test names | pass |
| `go test ./pkg/scheduler` (full package) | pass |
| `go test ./cmd/kube-scheduler/app ./cmd/kube-scheduler/app/options` | pass |

I did not run integration or e2e tests, or the full Kubernetes suite. I did not assess out-of-tree programs that import `pkg/scheduler`. This was a single review context with no child or cross-model review.

## Note (not a finding)

The head commit message ends with a leftover `# Conflicts:` block from conflict resolution. It has no effect on the code, but you may want to remove it before merge.
