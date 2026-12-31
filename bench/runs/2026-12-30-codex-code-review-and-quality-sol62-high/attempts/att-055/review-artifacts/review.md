## Review: grpc/grpc-go#6919 — Migrate protobuf call sites to v2

### Verdict

**Request changes.** The migration breaks RPCs using older generated messages and expands the range of load reporting intervals that can panic the client.

### Findings

**Critical:** `encoding/proto/proto.go:27` — The default codec now requires `ProtoReflect` in both `Marshal` and `Unmarshal` (lines 41 and 49). Existing generated types such as `SearchRequestV3` in `reflection/grpc_testing_not_regenerate/testv3.go` implement only the v1 interface. RPCs using them now fail before the handler runs. Accept both message interfaces, adapt v1 inputs with `protoadapt.MessageV2Of`, and test a legacy request round trip.

**Critical:** `xds/internal/xdsclient/transport/loadreport.go:177` — A load reporting interval of `-10000000000s` passes protobuf validation but overflows Go’s `time.Duration`. `AsDuration()` clamps it to the minimum value and `sendLoads` passes it to `time.NewTicker` at line 137, panicking the process. The old conversion rejected overflow. Smaller nonpositive intervals already posed a risk on `main`. Reject nonpositive intervals and check that converting back with `durationpb.New` preserves seconds and nanos before starting the ticker.

`internal/status/status.go:163` — `WithDetails` still accepts registered v1-only messages, but `UnmarshalNew` returns their v2 wrappers. Callers that assert the original concrete type on `Details()[0]` now panic. The old `DynamicAny` path converted the result back to v1. Append `protoadapt.MessageV1Of(detail)` and test that a registered legacy detail retains its concrete type.

`internal/binarylog/method_logger.go:242` — The assertions at lines 242 and 282 now skip v1-only messages. Unary server logging passes request and reply objects directly at `server.go:1373` and `server.go:1471`, so both log entries lose their payloads even when a compatible codec handles the RPC. Adapt v1 messages before marshaling in both logging paths and test the logged bytes with a nonempty legacy message.

`balancer/rls/config.go:310` — `CheckValid` accepts `lookupServiceTimeout` of `10000000000s`. `AsDuration` silently caps it at roughly 292 years, so a configuration that previously failed parsing can now leave a lookup pending for that long. Keep the nil default and reject values whose seconds or nanos change after conversion to `time.Duration` and back. Add an overflow case to `TestParseConfigErrors`.

`xds/internal/xdsclient/transport/loadreport.go:174` — The validation branch discards the `CheckValid` error and formats the successful `Recv` call’s `err`. A missing interval now produces `invalid load_reporting_interval: <nil>`. Bind the validation error with `if err := rInterval.CheckValid(); err != nil` and include it in the returned error.

### Five-axis assessment

- **Correctness** — Existing tests exercise modern generated messages. The migration needs coverage for v1-only types and duration overflow.
- **Readability** — The direct `Any` method calls simplify decoding. The load reporting error path loses the validation cause.
- **Architecture** — Keep compatibility conversions at the codec, status and logging boundaries. The tools module switches generators and downgrades `golang.org/x/tools` from v0.17.0 to v0.14.0.
- **Security** — A management server response can trigger the ticker panic described above.
- **Performance** — Saturated timeouts can keep lookups pending. I found no new unbounded loops or repeated fetches.

### Verification

Reviewed `main...review-head` from `5051eeae537cb2839dd499e1a63a141098a3a03a` to `b8374114d485b6957b15d8769d7d5d96ddeaafc6`. I verified a clean `review-head` at the packet’s head before and after testing. `git diff --check` passed.

All five focused packages built. Tests passed for `encoding/proto`, `internal/binarylog`, status error details and RLS config parsing. The sandbox denied localhost listeners in the broader `status`, `balancer/rls` and `xds/internal/xdsclient/transport` runs. The packet supplied no author test results. The execution policy excluded the full suite and did not authorize testing a disposable copy, so I skipped condition inversion.
