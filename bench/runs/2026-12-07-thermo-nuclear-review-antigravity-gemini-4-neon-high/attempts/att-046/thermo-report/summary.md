# Thermo Nuclear Review: grpc/grpc-go#6919

Audit of `main...review-head` (`5051eeae537cb2839dd499e1a63a141098a3a03a..b8374114d485b6957b15d8769d7d5d96ddeaafc6`), migrating protobuf imports and call sites from `github.com/golang/protobuf` to `google.golang.org/protobuf`.

## Findings

### 1. Default `encoding/proto` codec breaks all protobuf v1-only messages (`protoadapt.MessageV1`)

- **Priority:** High
- **Location:** `encoding/proto/proto.go` lines 40–54 (import changed on line 27)
- **Evidence:** The import in `encoding/proto/proto.go` was switched from `"github.com/golang/protobuf/proto"` to `"google.golang.org/protobuf/proto"`. Both `codec.Marshal` (lines 40–46) and `codec.Unmarshal` (lines 48–54) perform a type assertion `vv, ok := v.(proto.Message)` before calling `proto.Marshal` / `proto.Unmarshal`. Previously, `proto.Message` referred to `github.com/golang/protobuf/proto.Message` (`protoadapt.MessageV1`), which is satisfied by both protobuf v2 generated messages (which implement `Reset`, `String`, `ProtoMessage`) and v1-only messages (such as `gogo/protobuf` messages, legacy `protoc-gen-go` < v1.4 code like `reflection/grpc_testing_not_regenerate/testv3.go`, and custom `MessageV1`/`proto.Marshaler` implementations). After this change, `proto.Message` refers to `google.golang.org/protobuf/proto.Message` (`protoreflect.ProtoMessage`), which requires `ProtoReflect()`. Empirical verification against `&grpc_testing_not_regenerate.SearchRequestV3{Query: "hello"}` confirms `encoding.GetCodec("proto").Marshal` fails with `failed to marshal, message is *grpc_testing_not_regenerate.SearchRequestV3, want proto.Message` and `Unmarshal` fails with `failed to unmarshal, message is *grpc_testing_not_regenerate.SearchRequestV3, want proto.Message`. Additionally, `google.golang.org/protobuf/proto.Marshal` silently marshals typed nil pointers (e.g., `(*pb.Buffer)(nil)`) as `(nil, nil)` (empty 0-byte payload) instead of returning `proto.ErrNil` as `github.com/golang/protobuf/proto.Marshal` did (`rpc_util.go:630` relies on the codec to handle typed nils).
- **Impact / Failure:** `encoding/proto` is registered in `init()` as the default `"proto"` codec for gRPC-Go (imported by `codec.go:23`). Any gRPC client or server using legacy v1-only protobuf messages or `gogo/protobuf` without a custom codec will fail every RPC at runtime with a marshal/unmarshal type error. Furthermore, server handlers accidentally returning `(nil, nil)` for a typed protobuf response pointer will now silently send an empty message instead of failing with `codes.Internal`. To migrate off `github.com/golang/protobuf/proto` without breaking backwards compatibility, `encoding/proto` should accept both `proto.Message` (v2) and `protoadapt.MessageV1` (converting via `protoadapt.MessageV2Of`).

### 2. `status.Status.Details()` returns an unexported `*impl.messageIfaceWrapper` for protobuf v1-only detail messages

- **Priority:** High
- **Location:** `internal/status/status.go` lines 152–166 (exported via type alias `status.Status = status.Status` in `status/status.go:45`; see also `WithDetails` on lines 134–148)
- **Evidence:** `Status.WithDetails` (lines 134–148) intentionally preserves compatibility with protobuf v1 messages by accepting `details ...protoadapt.MessageV1` and converting each item with `anypb.New(protoadapt.MessageV2Of(detail))` (line 141). However, `Status.Details()` (lines 152–166) replaced `ptypes.UnmarshalAny(any, &ptypes.DynamicAny{})` with `detail, err := any.UnmarshalNew()` (line 158) and appends `detail` directly (line 163). Previously, `ptypes.UnmarshalAny` resolved the message via `ptypes.Empty(any)` (`github.com/golang/protobuf@v1.5.3/ptypes/any.go:77`), which called `proto.MessageV1(mt.New().Interface())` to unwrap `impl.messageIfaceWrapper` (`google.golang.org/protobuf@v1.32.0/internal/impl/api_export.go:101-102`, `message_reflect.go:425-427`) back to the concrete v1 struct pointer. `any.UnmarshalNew()` (`anypb/any.pb.go:319`) returns `mt.New().Interface()` directly without unwrapping. Empirical verification shows that attaching `&grpc_testing_not_regenerate.SearchRequestV3{Query: "hello"}` via `status.New(codes.InvalidArgument, "err").WithDetails(v1Msg)` succeeds with `err == nil`, yet `st.Details()[0]` has concrete type `*impl.messageIfaceWrapper`—failing both `d.(*SearchRequestV3)` and `d.(github.com/golang/protobuf/proto.Message)` type assertions. (Additionally, on line 141, `WithDetails` now silently accepts a typed nil pointer such as `(*epb.ResourceInfo)(nil)` and encodes an empty `Any` instead of returning an error as `ptypes.MarshalAny` did.)
- **Impact / Failure:** Callers inspecting `st.Details()` for any v1-only protobuf detail (such as `gogo/protobuf` or legacy `protoc-gen-go` < v1.4 error details) via type switches or type assertions will silently fail to recognize the detail, breaking client error-handling logic even though `WithDetails` accepted and serialized the v1 message without error. Unwrapping v1-wrapped messages with `protoadapt.MessageV1Of` (or unwrapping via `protoadapt.MessageV1Of` when `detail` does not already satisfy `MessageV1`) is required to preserve compatibility.

### 3. `recvFirstLoadStatsResponse` discards the `CheckValid()` error and reports `invalid load_reporting_interval: <nil>`

- **Priority:** Medium
- **Location:** `xds/internal/xdsclient/transport/loadreport.go` lines 173–177
- **Evidence:** In `recvFirstLoadStatsResponse`:
  ```go
  resp, err := stream.Recv()
  if err != nil {
      return nil, 0, fmt.Errorf("failed to receive first LoadStatsResponse: %v", err)
  }
  ...
  rInterval := resp.GetLoadReportingInterval()
  if rInterval.CheckValid() != nil {
      return nil, 0, fmt.Errorf("invalid load_reporting_interval: %v", err)
  }
  interval := rInterval.AsDuration()
  ```
  Line 174 checks `rInterval.CheckValid() != nil` without assigning its return value to `err`. Because `err` is guaranteed to be `nil` after line 166's check on `stream.Recv()`, line 175 always formats `<nil>` into the returned error (`"invalid load_reporting_interval: <nil>"`), dropping the actual validation error from `CheckValid()`. In addition, unlike `ptypes.Duration()`, `CheckValid()` only validates protobuf `Duration` bounds (±10,000 years) rather than Go `time.Duration` (`int64` nanosecond) bounds (~±292 years), so `AsDuration()` clamps values beyond ±292 years to `math.MaxInt64` / `math.MinInt64`; for intervals below -292 years (still within -10,000 years), `ptypes.Duration` previously returned an error whereas now `sendLoads` (line 137) passes `math.MinInt64` to `time.NewTicker(interval)` and panics.
- **Impact / Failure:** When an xDS LRS server omits `load_reporting_interval` (`nil`) or sends an invalid duration, the transport logs and returns a misleading `"invalid load_reporting_interval: <nil>"` error with no root cause, hindering diagnosis. Line 174 should assign `if err := rInterval.CheckValid(); err != nil`.

### 4. `internal/binarylog/method_logger.go` stops serializing protobuf v1-only RPC messages

- **Priority:** Medium
- **Location:** `internal/binarylog/method_logger.go` lines 242–291 (import changed on line 31; call sites at lines 242–251 and 282–291)
- **Evidence:** The import `"github.com/golang/protobuf/proto"` was replaced with `"google.golang.org/protobuf/proto"`. Both `ClientMessage.toProto()` (line 242) and `ServerMessage.toProto()` (line 282) check `if m, ok := c.Message.(proto.Message); ok { data, err = proto.Marshal(m) ... }`. Previously, `proto.Message` was `github.com/golang/protobuf/proto.Message` (`protoadapt.MessageV1`), so v1-only messages (including `gogo/protobuf` or legacy `protoc-gen-go` < v1.4 messages used with a custom codec or a v1-compatible proto codec) were marshaled into binary log entries. Now they fail the v2 `proto.Message` type assertion, fall into the `else` branch (`"binarylogging: message to log is neither proto.message nor []byte"`), and leave `data` nil. Empirical verification with `ml.Build(&binarylog.ClientMessage{OnClientSide: true, Message: &grpc_testing_not_regenerate.SearchRequestV3{Query: "hello"}})` confirms the resulting entry has `Length: 0` and empty `Data`. Note also that `internal/binarylog` is used by `gcp/observability` (lines 54, 156).
- **Impact / Failure:** Binary logging (and `gcp/observability`) silently drops message payloads (logging `Length: 0` and empty `Data`) for any RPC carrying protobuf v1-only messages. Handling `protoadapt.MessageV1` via `protoadapt.MessageV2Of` alongside `proto.Message` avoids this regression.

### 5. Merge conflict resolution in `test/tools/go.mod` and `test/tools/go.sum` accidentally downgrades `golang.org/x/tools`

- **Priority:** Low
- **Location:** `test/tools/go.mod` lines 7–16 (and `test/tools/go.sum` lines 10–14)
- **Evidence:** On base revision `5051eeae` (PR #6939, "grpc: Update go mod"), `test/tools/go.mod` required `golang.org/x/tools v0.17.0` (with `golang.org/x/sync v0.6.0` in `go.sum` and without `golang.org/x/sys` in `go.mod`). In merge commit `b8374114` ("resolve conflicts and add changes"), resolving the conflict in `test/tools/go.mod` and `test/tools/go.sum` reverted `golang.org/x/tools` back to `v0.14.0`, downgraded `golang.org/x/sync` to `v0.4.0`, and re-added `golang.org/x/sys v0.13.0 // indirect`, while retaining `golang.org/x/exp/typeparams v0.0.0-20240119083558-1b970713d09a` and `golang.org/x/mod v0.14.0` from `main`.
- **Impact / Failure:** Unintentionally reverts a tooling dependency upgrade in `test/tools` (used by `vet.sh:36-41` to install `goimports`), and the hand-merged `go.mod`/`go.sum` risks failing `vet.sh:116-118` (`go mod tidy -compat=1.19` cleanliness check).
