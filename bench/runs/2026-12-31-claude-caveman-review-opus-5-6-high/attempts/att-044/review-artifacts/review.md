encoding/proto/proto.go:L41-53: 🔴 bug: default codec now asserts v2 `proto.Message`, so v1-only messages (old protoc-gen-go/gogo, no `ProtoReflect`) fail every RPC with "failed to marshal, message is *T, want proto.Message". Worked before. Accept both: switch on `proto.Message` and `protoadapt.MessageV1` (via `protoadapt.MessageV2Of`) in `Marshal` and `Unmarshal`, add v1-only codec test.

internal/status/status.go:L163: 🔴 bug: `UnmarshalNew()` returns `*impl.messageIfaceWrapper` for v1-only details, not the user's type. Caller `d.(*MyDetail)` silently stops matching; `ptypes.DynamicAny` returned the concrete type. Append `protoadapt.MessageV1Of(detail)`, add v1-only `Details()` test.

xds/internal/xdsclient/transport/loadreport.go:L174-175: 🔴 bug: `CheckValid()` error dropped; logged `err` is the nil one from `stream.Recv()`. Bad interval prints "invalid load_reporting_interval: <nil>". Use `if err := rInterval.CheckValid(); err != nil`.

internal/binarylog/method_logger.go:L242, L282: 🟡 risk: same v2-only assertion. v1-only messages hit the `else` branch and get logged with empty `Data` and `Length: 0`. Add a `protoadapt.MessageV1` case in `ClientMessage.toProto` and `ServerMessage.toProto`.

encoding/proto/proto.go:L45: 🟡 risk: v2 `proto.Marshal` encodes a typed-nil message as empty bytes with nil error; v1 returned `ErrNil`. Handler doing `return (*Resp)(nil), nil` now sends an empty OK response instead of failing. Reject invalid messages (`!vv.ProtoReflect().IsValid()`), or call out the change in release notes.

test/tools/go.mod:L7: 🟡 risk: `golang.org/x/tools` downgraded v0.17.0 → v0.14.0, undoing the bump from #6939; looks like a bad merge resolution. Restore v0.17.0 and rerun `go mod tidy` in `test/tools`.

internal/pretty/pretty.go:L39-61: 🔵 nit: both proto branches now do the same `protojson` marshal, and `protov1` import stays only for the type and `MessageV2`. Use `protoadapt.MessageV1`/`MessageV2Of` to convert, share one marshal path, drop the `golang/protobuf` import.

xds/internal/xdsclient/bootstrap/bootstrap.go:L32: ❓ q: `jsonpb` still here, plus `golang/protobuf` in `credentials/credentials.go:L31` and `channelz/service`. Left for a follow-up on purpose?
