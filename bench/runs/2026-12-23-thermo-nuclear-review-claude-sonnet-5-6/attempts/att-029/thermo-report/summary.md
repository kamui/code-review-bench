# Thermo-nuclear review: grpc/grpc-go#6919 (`5051eeae..b8374114`)

This is not safe to merge as it stands. The import swap changes which Go interface `proto.Message` refers to. The old one is the APIv1 method set (`Reset`, `String`, `ProtoMessage`) and the new one requires `ProtoReflect()`. That change breaks the default codec and `Status.Details()` for APIv1-only messages. It also changes how nil messages are handled.

I found no security vulnerability and no feature-gate leak in the range.

**How this was checked.** I ran a temporary probe test through `go test -overlay` against head. I ran it again with `encoding/proto/proto.go`, `internal/status/status.go` and the `internal/binarylog` sources swapped back to their base versions. The "APIv1-only" message in these probes is hand-written and registered with `github.com/golang/protobuf`; I did not test gogo/protobuf itself. `go vet` passed on the changed root-module packages and on `examples/route_guide`. The tests for `./status`, `./encoding/proto`, `./internal/binarylog` and `./xds/internal/xdsclient/transport` passed. The full test suite was not run. This was a single review context, with no cross-model review.

## Findings

### 1. [P1] The default codec now rejects every APIv1-only message

`encoding/proto/proto.go:27` and `:40-54`

The only edit to this file swaps `github.com/golang/protobuf/proto` for `google.golang.org/protobuf/proto`. The type assertions `v.(proto.Message)` in `Marshal` and `Unmarshal` therefore now demand `ProtoReflect()`. The old code accepted any `Reset`/`String`/`ProtoMessage` type and adapted it internally, including types with their own `Marshal`/`Unmarshal` methods.

Probe results for the same APIv1-only value:

- Base: `Marshal` returns `0a0178` with no error, and `Unmarshal` succeeds.
- Head: `failed to marshal, message is *proto_test.Legacy, want proto.Message`, and the matching error from `Unmarshal`.

This is the codec used by default for every RPC. Anyone using code from a pre-1.4 `protoc-gen-go`, gogo/protobuf output or hand-written messages will have their RPCs fail at runtime after upgrading. Nothing fails at compile time, because the codec takes `any`. The repository itself still carries a message set of this kind (`reflection/grpc_testing_not_regenerate/testv3.go`), though only for reflection tests.

A fix is to accept both shapes, adapting APIv1 values with `protoadapt.MessageV2Of`, and to add a codec test that uses an APIv1-only message.

### 2. [P2] `Status.Details()` returns an opaque wrapper instead of the caller's type for APIv1-only messages

`internal/status/status.go:158-164`

The old code used `ptypes.UnmarshalAny` into a `DynamicAny` and appended `detail.Message`. That is an APIv1 value, unwrapped back to the registered concrete Go type. The new code appends the result of `any.UnmarshalNew()` directly. For an APIv1-only registered type, that result is protobuf-go's legacy wrapper.

Probe results for `WithDetails(&Legacy{...})` followed by `Details()[0]`:

- Base: `*proto_test.Legacy`. Both the `*Legacy` assertion and the APIv1 `proto.Message` assertion succeed.
- Head: `*impl.messageIfaceWrapper`. Both assertions fail.

`Details()` is public through `google.golang.org/grpc/status`. A client doing `switch d := d.(type) { case *mypb.ErrorInfo: ... }` will silently fall through to its default branch, so its error handling changes with no error reported. Passing each result through `protoadapt.MessageV1Of` before appending would restore the old types.

The updated test at `status/status_test.go:359` now asserts to `protoreflect.ProtoMessage` and uses only APIv2 messages, so it cannot catch this.

### 3. [P2] A nil message is now sent as a successful empty message instead of failing

`encoding/proto/proto.go:45`, and `internal/status/status.go:141` for details

APIv1 `proto.Marshal` returned `ErrNil` for a typed-nil pointer. APIv2 `proto.Marshal` returns no bytes and no error.

I checked this end to end with a real server and client, using a unary handler that does `return nil, nil`:

- Base: the server logs `failed to encode response`, and the client gets `code = Internal ... proto: Marshal called with nil`.
- Head: the client gets `code=OK`, an empty response and `err=<nil>`.

A handler bug that used to surface as an error now reports success with all-default field values. A client passing a typed-nil request will likewise send an empty request rather than fail locally.

The same applies to status details. `WithDetails((*testpb.SimpleResponse)(nil))` returned `proto: Marshal called with nil` at base and returns no error at head, so an empty detail is attached.

If this is not intended, the codec and `WithDetails` need an explicit `ProtoReflect().IsValid()` check.

### 4. [P2] Binary logging records an empty payload for APIv1-only unary server responses

`internal/binarylog/method_logger.go:282-291`, reached from `server.go:1470-1472`

The unary server path passes the handler's `reply` object, not its serialized bytes, into `binarylog.ServerMessage`. `toProto` asserts `c.Message.(proto.Message)`, which is now the APIv2 interface. An APIv1-only reply fails that assertion and is not a `[]byte` either. It is logged only as "neither proto.message nor []byte".

Probe results:

- Base: `length=3 data=0a0178`.
- Head: `length=0 data=` (empty).

With binary logging enabled, the RPC can succeed while the log silently loses the response body. This hits custom codecs that carry APIv1 messages today. It would still hit default-codec users after finding 1 is fixed, so it needs its own fix (the same APIv1 adaptation). `ClientMessage` has the same assertion at `:242`, but the in-tree callers I traced pass it bytes.

### 5. [P3] The LRS invalid-interval error now prints `<nil>`

`xds/internal/xdsclient/transport/loadreport.go:174-175`

The code tests `rInterval.CheckValid() != nil` but discards that error. It then formats `err`, which is the `stream.Recv()` error and is necessarily nil at this point. A missing or malformed `load_reporting_interval` now produces `invalid load_reporting_interval: <nil>`, which drops the reason the old code reported. Capture the `CheckValid` result and format it.

### 6. [P3] `WithDetails` now panics when given a `*ptypes.DynamicAny`

`internal/status/status.go:141`

`ptypes.MarshalAny` explicitly unwrapped `DynamicAny` to its inner message. `anypb.New(protoadapt.MessageV2Of(detail))` does not.

Probe results for `WithDetails(&ptypes.DynamicAny{Message: &epb.DebugInfo{...}})`:

- Base: type URL `type.googleapis.com/google.rpc.DebugInfo` with a 3-byte value.
- Head: `panic: interface conversion: protoreflect.Message is ptypes.dynamicAny, not *impl.messageReflectWrapper`.

`DynamicAny` is deprecated and this use is probably rare. But the call still compiles, and a panic in a server handler takes down the process unless the application has a recovery interceptor.

### 7. [P3] Durations that overflow `time.Duration` are now silently clamped instead of rejected

`balancer/rls/config.go:310` and `xds/internal/xdsclient/transport/loadreport.go:174-177`

`ptypes.Duration` returned an error when a valid protobuf duration did not fit in `time.Duration` (roughly 292 years). `CheckValid()` only enforces the protobuf range of about 10,000 years, and `AsDuration()` saturates. For `10000000000s`, the probe shows `CheckValid=<nil>` and `AsDuration=2562047h47m16.854775807s`.

An RLS `lookupServiceTimeout` of that size was a config error and is now accepted as an effectively infinite timeout. An LRS server sending that interval used to cause a stream error, and now yields a ticker that never fires, so no load is ever reported. Both need misconfigured input.

### 8. [P3] The tools module is downgraded, undoing part of the base commit's dependency update

`test/tools/go.mod:7` and `:16`, plus `test/tools/go.sum`

The base commit (`5051eeae`, "grpc: Update go mod (#6939)") moved `golang.org/x/tools` to v0.17.0. This range puts it back to v0.14.0 and re-adds `golang.org/x/sys v0.13.0`. The migration does not need either change; it looks like stale branch state kept during conflict resolution.

`vet.sh -install` builds `goimports` and `staticcheck` from this module, so developers and CI would get tools built against the older library. I did not observe or test a resulting lint difference. Restore v0.17.0 and keep only the `golang/protobuf` to `google.golang.org/protobuf` change.
