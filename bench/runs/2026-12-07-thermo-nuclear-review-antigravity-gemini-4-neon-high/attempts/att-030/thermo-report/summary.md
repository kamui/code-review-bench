# Thermo Nuclear Review: grpc/grpc-go#6919

Audit range: `5051eeae537cb2839dd499e1a63a141098a3a03a..b8374114d485b6957b15d8769d7d5d96ddeaafc6` (`main...review-head`).

## Findings

### 1. Default protobuf codec breaks protobuf API v1 messages (and changes typed-nil marshaling)

- **Priority:** High
- **File and lines:** `encoding/proto/proto.go:40-54` (import changed at line 27)
- **Evidence:** `encoding/proto/proto.go` changed its import from `github.com/golang/protobuf/proto` (v1) to `google.golang.org/protobuf/proto` (v2) without updating `codec.Marshal` or `codec.Unmarshal`. Both methods assert `vv, ok := v.(proto.Message)`, which now requires `protoreflect.ProtoMessage` (`ProtoReflect() protoreflect.Message`) instead of `protoiface.MessageV1` (`Reset() / String() / ProtoMessage()`). Previously, `github.com/golang/protobuf/proto.Marshal` and `Unmarshal` converted any v1 `proto.Message` via `MessageV2(m)` (`protoimpl.X.ProtoMessageV2Of`), supporting v2 generated messages, legacy `protoc-gen-go` v1.x messages, `gogo/protobuf` messages, and custom `proto.Message`/`Marshaler`/`Unmarshaler` implementations. Running `encoding.GetCodec("proto")` against `reflection/grpc_testing_not_regenerate.SearchResponseV3` (a legacy v1-only proto in this repo) now fails with `failed to marshal, message is *grpc_testing_not_regenerate.SearchResponseV3, want proto.Message` and `failed to unmarshal, message is *grpc_testing_not_regenerate.SearchResponseV3, want proto.Message`. In addition, `v2 proto.Marshal` returns `(nil, nil)` for a typed-nil message pointer (e.g., `(*testpb.Empty)(nil)`), whereas `v1 proto.Marshal` returned `proto.ErrNil` — which `rpc_util.go:630-635` (`encode`, noting `// NOTE: typed nils will not be caught by this check`) relied on to fail with `codes.Internal`. This breakage is unintended: commit `c784e0a7` explicitly preserved `protoadapt.MessageV1` compatibility for `Status.WithDetails`.
- **Impact:** Breaks every gRPC client and server relying on the default `"proto"` codec with protobuf v1-only messages (including `gogo/protobuf` and legacy `protoc-gen-go` v1.x generated code) at runtime, and silently sends empty payloads instead of returning a marshaling error when a typed-nil protobuf pointer is passed to an RPC. Supporting `proto.Message` with a fallback for `protoadapt.MessageV1` (converted via `protoadapt.MessageV2Of`) preserves backward compatibility while eliminating the `github.com/golang/protobuf/proto` dependency.

### 2. `Status.Details()` returns an unexported protobuf wrapper for v1-only detail messages (and `Status.WithDetails()` accepts typed nils)

- **Priority:** High
- **File and lines:** `internal/status/status.go:134-166` (`Status.WithDetails` at lines 134-148 and `Status.Details` at lines 152-166; re-exported via `type Status = status.Status` in `status/status.go:45`)
- **Evidence:** `Status.WithDetails` explicitly preserves `protoadapt.MessageV1` as its parameter type and converts each detail via `anypb.New(protoadapt.MessageV2Of(detail))` so callers can continue attaching v1-only messages. However, `Status.Details()` replaced `ptypes.UnmarshalAny(any, &ptypes.DynamicAny{})` with `detail, err := any.UnmarshalNew()` and appends `detail` directly (`details = append(details, detail)`). Previously, `ptypes.UnmarshalAny` called `ptypes.Empty(any)` (`github.com/golang/protobuf@v1.5.3/ptypes/any.go:77`), which called `proto.MessageV1(mt.New().Interface())`, unwrapping `*impl.messageIfaceWrapper` (`google.golang.org/protobuf@v1.32.0/internal/impl/api_export.go:101-102`, `message_reflect.go:422-427`) back to the concrete v1 struct pointer while leaving v2 messages that implement `MessageV1` untouched. Verified empirically with `&grpc_testing_not_regenerate.SearchResponseV3{}`: `status.New(codes.Internal, "boom").WithDetails(v1Msg)` succeeds, but `st.Details()[0]` now has concrete type `*impl.messageIfaceWrapper`, failing both `detail.(*pbv3.SearchResponseV3)` and `detail.(protoadapt.MessageV1)`. Separately, at line 141, `anypb.New(protoadapt.MessageV2Of((*testpb.Empty)(nil)))` now succeeds and attaches an empty `Any` with the message's `TypeUrl` instead of returning `proto.ErrNil` as `ptypes.MarshalAny` previously did.
- **Impact:** Breaks error-detail decoding for any caller using protobuf v1-only error detail types (such as legacy `protoc-gen-go` v1.x or `gogo/protobuf` messages): `WithDetails` accepts and serializes them, but `Details()` returns an unexported `*impl.messageIfaceWrapper` so downstream type assertions and type switches (`switch d := detail.(type) { case *MyV1Detail: ... }`) silently fail to match. Unwrapping via `protoadapt.MessageV1Of(detail)` (for messages implementing `unwrapper`/v1) restores the prior concrete return types without affecting v2 messages.

### 3. `recvFirstLoadStatsResponse` drops `CheckValid()` error and logs `<nil>`

- **Priority:** Medium
- **File and lines:** `xds/internal/xdsclient/transport/loadreport.go:173-177`
- **Evidence:** In `recvFirstLoadStatsResponse`, `resp, err := stream.Recv()` at line 165 returns early at line 166 if `err != nil`, so `err` is guaranteed to be `nil` at line 173. The PR replaced `interval, err := ptypes.Duration(resp.GetLoadReportingInterval())` with:
  `rInterval := resp.GetLoadReportingInterval()`
  `if rInterval.CheckValid() != nil { return nil, 0, fmt.Errorf("invalid load_reporting_interval: %v", err) }`
  Because the return value of `rInterval.CheckValid()` is never assigned to `err`, `fmt.Errorf` formats the pre-existing `nil` `err`.
- **Impact:** Whenever an LRS server sends a missing (`nil`) or invalid `load_reporting_interval`, gRPC discards the validation error reason and returns `"invalid load_reporting_interval: <nil>"`, impairing error reporting and troubleshooting of xDS LRS control-plane failures.

### 4. Binary logging silently drops payloads for protobuf v1-only RPC messages

- **Priority:** Medium
- **File and lines:** `internal/binarylog/method_logger.go:242-291` (`ClientMessage.toProto` at lines 242-251 and `ServerMessage.toProto` at lines 282-291)
- **Evidence:** `internal/binarylog/method_logger.go` switched its import from `github.com/golang/protobuf/proto` to `google.golang.org/protobuf/proto`. Both `ClientMessage.toProto()` (line 242) and `ServerMessage.toProto()` (line 282) check `if m, ok := c.Message.(proto.Message); ok { data, err = proto.Marshal(m) ... }`. In `server.go:1470-1472` (`processUnaryRPC`), gRPC constructs `&binarylog.ServerMessage{Message: reply}` with the handler's raw Go response message rather than encoded `[]byte`. Because `proto.Message` is now v2 `protoreflect.ProtoMessage`, any v1-only protobuf message (used via a custom codec or once `encoding/proto` restores v1 support) fails this type assertion and falls into the `else` branch.
- **Impact:** With binary logging enabled, unary server responses (and any direct `ClientMessage`/`ServerMessage` callers) using protobuf v1-only messages silently log empty payloads (`Message{Length: 0, Data: nil}`) and emit `"binarylogging: message to log is neither proto.message nor []byte"` instead of logging the serialized message bytes.

### 5. Merge-conflict resolution in `test/tools/go.mod` accidentally downgrades `golang.org/x/tools`

- **Priority:** Low
- **File and lines:** `test/tools/go.mod:7-16` (and `test/tools/go.sum:11-18`)
- **Evidence:** Base commit `5051eeae` (`grpc: Update go mod (#6939)`) updated `golang.org/x/tools` in `test/tools/go.mod` from `v0.15.0` to `v0.17.0` and removed `golang.org/x/sys`. When resolving merge conflicts in commit `b8374114`, `test/tools/go.mod` reverted `golang.org/x/tools` back to `v0.14.0` (older than both #6939 and #6795), re-added `golang.org/x/sys v0.13.0 // indirect`, and downgraded `golang.org/x/sync` in `test/tools/go.sum` from `v0.6.0` to `v0.4.0`.
- **Impact:** `vet.sh -install` (`vet.sh:36-41`) installs `golang.org/x/tools/cmd/goimports` from `test/tools`, so this unintendedly downgrades the pinned `goimports` version used by local `make vet` and CI runs.
