# Thermo-nuclear review: grpc/grpc-go#6919 (`5051eeae..b8374114`)

This change is not safe to merge as it stands. Most of it is a mechanical import swap, but swapping `github.com/golang/protobuf/proto` for `google.golang.org/protobuf/proto` also changes which interface `proto.Message` means, and several runtime behaviours change with it. The most serious effect is that the default codec now rejects legacy (APIv1-only) messages.

I confirmed findings 1 to 4 by running the same probes against the head and against the base versions of the relevant files, using `go test -overlay` from the work directory.

## 1. [P1] The default codec no longer accepts APIv1-only messages

`encoding/proto/proto.go`, lines 27 and 40-54.

The import change turns the `v.(proto.Message)` assertions in `codec.Marshal` and `codec.Unmarshal` from "has `Reset`, `String` and `ProtoMessage`" (APIv1) into "has `ProtoReflect`" (APIv2). A message that implements only the APIv1 methods now fails the assertion. This covers output from old `protoc-gen-go` versions and from gogo/protobuf.

I tested a hand-written APIv1 message, not gogo-generated code. At base, `Marshal` returns `0a0178` and `Unmarshal` succeeds. At head, they return `failed to marshal, message is *probe_test.legacy, want proto.Message` and the matching unmarshal error.

The result is that every RPC using such a type with the default `proto` codec fails after upgrading, on both client and server. This is the codec every gRPC-Go user gets unless they register another. The codec needs to adapt APIv1 values, for example with `protoadapt.MessageV2Of`, before marshalling and unmarshalling.

## 2. [P2] A typed-nil response is now sent as a successful empty message

`encoding/proto/proto.go`, lines 40-45.

The two libraries treat a typed-nil pointer differently. The old `golang/protobuf` `Marshal` returned `proto: Marshal called with nil`. The new `proto.Marshal` returns `nil, nil`.

A unary handler that does `return nil, nil` reaches the codec with a non-nil interface holding a nil `*SimpleResponse`. I ran that RPC end to end:

- At base, the client gets `code = Internal ... error while marshaling: proto: Marshal called with nil`.
- At head, the client gets `code = OK` and an empty response.

A server bug that used to surface as an error now looks like success, so clients will act on zero-valued data. The same codec path serves client requests and stream sends, so a nil message there is also sent as empty. If this is not intended, the codec should keep rejecting typed-nil messages.

## 3. [P2] `Status.Details()` returns an internal wrapper for APIv1 detail types

`internal/status/status.go`, lines 152-165 (the public `status.Status.Details`).

The old `ptypes.UnmarshalAny` with `DynamicAny` converted the resolved message back to its APIv1 Go type. `any.UnmarshalNew()` returns an APIv2 `proto.Message`, and line 163 appends it unchanged. For a legacy type registered in the `golang/protobuf` registry, that value is the protobuf runtime's wrapper.

In my probe, `WithDetails(&legacy{...})` followed by `Details()[0]` gives `*legacy` at base and `*impl.messageIfaceWrapper` at head.

Existing code such as `d.(*mypb.MyDetail)` or `switch d := d.(type)` silently stops matching, and error details are ignored or a one-value assertion panics. Modern generated types are not affected. Converting with `protoadapt.MessageV1Of(detail)` before appending would restore the old concrete type.

## 4. [P2] Binary logging drops payloads for APIv1 messages

`internal/binarylog/method_logger.go`, lines 242-251 and 282-291.

`ClientMessage.toProto` and `ServerMessage.toProto` now type-assert against the APIv2 interface. An APIv1 message that is not a `[]byte` falls into the `neither proto.message nor []byte` branch, which only logs at info level.

In my probe, the base logger records data `0a0178` with length 3. The head logger records empty data with length 0.

Users who carry APIv1 messages through a custom codec (the usual gogo setup) and have binary logging enabled will get entries with no payload, and no RPC error to tell them. This is a separate code path, so fixing the default codec (finding 1) does not fix it.

## 5. [P3] The invalid LRS interval error now reports `<nil>`

`xds/internal/xdsclient/transport/loadreport.go`, lines 173-176.

The code calls `rInterval.CheckValid()` but discards its result, then formats `err`. At that point `err` is the earlier `stream.Recv()` error, which is known to be nil. A missing or invalid `load_reporting_interval` from the management server therefore produces `invalid load_reporting_interval: <nil>`, losing the reason that the old `ptypes.Duration` error gave. Assign the `CheckValid()` result to `err` and format that. I found this by reading the code; no probe was needed.

## 6. [P3] The tools module downgrades `golang.org/x/tools` from v0.17.0 to v0.14.0

`test/tools/go.mod`, line 7 (with matching `test/tools/go.sum` changes).

The migration only needs to swap the `protoc-gen-go` dependency, but this also rolls `x/tools` back below the version on the base branch. It looks like a leftover from conflict resolution. `vet.sh` installs `goimports` from this module (lines 36-38), so lint runs would use the older tool. I did not observe a failure from it. Restore v0.17.0 and re-tidy.

## What was checked and not raised

- **`WithDetails` signature:** `protoadapt.MessageV1` is the same underlying type as the old `golang/protobuf` `proto.Message`, so existing callers still compile.
- **`WithDetails` with a typed nil:** it now succeeds where it used to return an error. This has the same cause as finding 2, but I consider it too marginal to list separately.
- **Out-of-range durations:** `AsDuration` clamps values beyond the `time.Duration` range, whereas `ptypes.Duration` returned an error. This affects only absurdly large values in RLS config and LRS responses.
- **`Any` handling in xDS:** the `MessageIs` and `UnmarshalTo` replacements match the old type-name matching.
- **Security and feature gates:** I found no security issue and no feature-gate change in the diff.

## Test coverage of this review

Focused tests passed at head for these areas:

- the root package, `status`, `encoding/proto`, `binarylog` and `internal/binarylog`
- `internal/testutils`, `internal/transport`, `internal/xds/rbac`, `credentials/alts`, `stats` and `orca`
- `balancer/rls` and `balancer/grpclb`
- the affected `xds/...` packages and `test/xds`

`./test` and `./xds` were compiled only, and `examples/route_guide` builds. The full repository suite, `vet.sh` and `go mod tidy` checks were not run. Passing tests do not cover findings 1 to 4.

This was a single-context review with no delegated or cross-model reviewers.
