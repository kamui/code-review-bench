# Review: grpc/grpc-go#6919, migrate protobuf imports to google.golang.org/protobuf

**Reviewed ref:** `review-head` at `b8374114d485b6957b15d8769d7d5d96ddeaafc6`. The checkout was clean (`git status --short` empty) and HEAD matches the PR head. Compared against `main` at `5051eeae537cb2839dd499e1a63a141098a3a03a`. The range is 68 files, +165/-174.

**Verdict: Request changes.** The migration is mostly mechanical, and the packages I checked compile and pass their focused tests. Two items are required before merge: a dropped error in the LRS interval check, and an unrelated dependency downgrade in `test/tools`. A third item, the default codec's behavior change, needs an explicit decision.

## Findings

Ordered by leverage.

**Required: Regression. The load_reporting_interval error drops its cause.** `xds/internal/xdsclient/transport/loadreport.go:174`

`rInterval.CheckValid()` is called, but its error is discarded. The message on the next line formats the outer `err`, which was already checked and is nil at that point. An invalid interval now yields `invalid load_reporting_interval: <nil>` where the previous `ptypes.Duration` path returned a validation error. Nil input does not panic, because `CheckValid` is nil-safe. The defect is in the message only. No test covers this branch; no test asserts on the "invalid load_reporting_interval" text. Fix: `if err := rInterval.CheckValid(); err != nil { return nil, 0, fmt.Errorf("invalid load_reporting_interval: %v", err) }`, then `interval := rInterval.AsDuration()`. Add a test for a nil and an out-of-range interval.

**Required: Unrelated dependency downgrade.** `test/tools/go.mod:7`

`golang.org/x/tools` moves from v0.17.0 to v0.14.0. `go.sum` also drops the `golang.org/x/sync` v0.6.0 hash in favor of v0.4.0 and adds `golang.org/x/sys` v0.13.0. The protobuf migration does not need any of this, and the change does not mention it. The skill's dependency discipline calls for one dependency per change, and a bulk tidy hides the cause of a regression. Fix: revert the x/tools, x/sync, and x/sys moves and keep only the `google.golang.org/protobuf` require and the `protoc-gen-go` import change, or explain why v0.14.0 is required. The module resolves offline under `-mod=readonly`, so the file is internally consistent. That does not justify the downgrade.

**Consider: Default proto codec now rejects messages that implement only the v1 interface.** `encoding/proto/proto.go:40`

`Marshal` and `Unmarshal` now assert `google.golang.org/protobuf/proto.Message`, which requires `ProtoReflect`. Before, the `github.com/golang/protobuf/proto.Message` assertion accepted pre-APIv2 generated messages, and golang/protobuf wrapped them internally. Those messages now fail with `want proto.Message`. Messages from protoc-gen-go v1.4 and later are unaffected. This is a public behavior change in the default codec. The change does not discuss it, and no test covers it. I did not exercise a real legacy-generated message. Decide whether the break is intended and record it in the change description and release notes. If it is not intended, keep the v1 assertion and bridge the input with `protoadapt.MessageV2Of`.

**Optional: Pre-existing. The migration is incomplete against its stated scope.** The base already has these non-test imports of `github.com/golang/protobuf`, and this change does not add them: `channelz/service/service.go:26-27`, `channelz/service/func_linux.go:24-25`, `credentials/credentials.go:31`, `reflection/grpc_testing_not_regenerate/testv3.go:41`, and `xds/internal/xdsclient/bootstrap/bootstrap.go:32` (jsonpb). `internal/pretty/pretty.go:27` is an intentional v1 bridge. The PR says it migrates "across the repository". Either migrate these, or state the exclusions and the follow-up.

**FYI: Observable error text change in `Status.Details()`.** `internal/status/status.go:158`

For an empty type URL, the error entry changes from `message type url "" is invalid` to `invalid empty type URL`. The status test expectation was edited to match. Callers that match on the text will see a difference. This is not a defect, but the change description should mention it.

**FYI: Source-compatible public signature change.** `internal/status/status.go:134`

`Status.WithDetails` moves from `...proto.Message` (golang/protobuf) to `...protoadapt.MessageV1`. The two interfaces have identical method sets, so individual arguments still compile. A `[]proto.Message` passed with `...` needs its element type changed, which is what the test diffs do.

## Five axes

- **Correctness:** Finding 1 is the only defect in an active path. The codec point in finding 3 is a compatibility question.
- **Readability:** Import grouping is clean in the changed files. No readability defects found.
- **Architecture:** Finding 2 is a dependency change outside the scope of the PR. Finding 3 is a public behavior change.
- **Security:** No new issues found.
- **Performance:** No regressions found. `pretty.ToJSON` moves from jsonpb to protojson; it is used on logging paths.

## Verification

- **Ref:** Verified clean and matched to the PR head, as described above.
- **Compile, with tests (`go vet`, offline, `GOPROXY=off`, `-mod=readonly`):** `./internal/status`, `./internal/pretty`, `./internal/binarylog`, `./internal/testutils/...`, `./encoding/proto`, `./xds/internal/xdsclient/transport`, `./xds/internal/xdsclient/xdsresource/...`, `./xds/internal/httpfilter/...`, `./xds/internal/clusterspecifier/...`, `./balancer/rls`, `./balancer/grpclb`, `./internal/transport`, and `./xds/internal/xdsclient/xdslbregistry/...` all passed.
- **Tests (`go test -count=1`, passed):** `./status`, `./encoding/proto`, `./internal/binarylog`, `./xds/internal/xdsclient/transport`, `./balancer/rls`, `./xds/internal/xdsclient/xdsresource/...`, `./xds/internal/httpfilter/...`. `./internal/status` and `./internal/pretty` have no test files.
- **Module resolution:** `go list` succeeds offline for `test/tools` and `examples/route_guide/server`.
- **Not run:** the full repository test suite (outside the allowance), `internal/transport` tests, `test/xds` e2e, `interop`, and building the examples.
- **Condition-inversion experiment: not performed.** The task did not explicitly permit testing a disposable copy, so the test-sufficiency judgment rests on reading. The concrete gap is finding 1: no test exercises an invalid or nil `load_reporting_interval`.
- **Review process:** single pass by one reviewing agent. No separate reviewer workers were started for this diff.

## Merge recommendation

**Request changes.** Required: finding 1 (restore the error cause and add a test) and finding 2 (revert or justify the `test/tools` downgrade). Finding 3 needs a decision on the codec's compatibility break. Findings 4 and 5 are optional or informational.
