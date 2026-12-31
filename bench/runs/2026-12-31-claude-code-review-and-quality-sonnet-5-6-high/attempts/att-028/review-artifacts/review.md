## Review: grpc/grpc-go#6919, migrate to `google.golang.org/protobuf`

**Verdict: Request changes.** The import swap is mostly mechanical and the changed packages' tests pass, but it changes runtime behavior. The two critical problems affect v1-only protobuf messages, which work at base and fail or change type at head.

**Reviewed ref:** `review-head` at `b8374114d485b6957b15d8769d7d5d96ddeaafc6`, against merge-base `5051eeae537cb2839dd499e1a63a141098a3a03a`. The checkout was clean.

### Findings

**Critical: the default codec now rejects v1-only protobuf messages** (`encoding/proto/proto.go:40-54`)

`proto.Message` changed from the `github.com/golang/protobuf` interface (`Reset`, `String`, `ProtoMessage`) to the APIv2 interface, which requires `ProtoReflect()`. Messages without it, such as output from old `protoc-gen-go` or gogo/protobuf and hand-written v1 types, can no longer be sent or received. A probe with such a type gives:

- head: `failed to marshal, message is *proto_test.legacyMsg, want proto.Message` (unmarshal fails the same way)
- base: marshals to `0a0178`, unmarshals with no error

This is the default codec for every RPC, so affected users would see all calls fail after upgrading. It should accept both kinds (suggested fix, not tested):

```go
func messageV2Of(v any) proto.Message {
	switch v := v.(type) {
	case protoadapt.MessageV1:
		return protoadapt.MessageV2Of(v)
	case protoadapt.MessageV2:
		return v
	}
	return nil
}
```

Use it in both `Marshal` and `Unmarshal`, and add a codec test with a v1-only message.

**Critical: `Status.Details()` returns an internal wrapper instead of the caller's v1 type** (`internal/status/status.go:158-163`)

`WithDetails` still accepts `protoadapt.MessageV1`, but `any.UnmarshalNew()` returns the APIv2 view. For a registered v1-only type, the probe gives:

- head: `*impl.messageIfaceWrapper`, so `d.(*probeLegacy)` fails
- base: `*status_test.probeLegacy`, and the assertion succeeds

Callers that type-switch on error details would silently skip them. Generated APIv2 messages are not affected. Suggested fix (not tested):

```go
details = append(details, protoadapt.MessageV1Of(detail))
```

Add a round-trip test with a v1-only detail type.

**A nil response from a handler now succeeds as an empty message** (`encoding/proto/proto.go:45`)

The old `proto.Marshal` returned `ErrNil` for a typed nil pointer. The APIv2 one returns no bytes and no error. An end-to-end probe with a unary handler doing `return nil, nil`:

- head: client gets `err=<nil>` and an empty response
- base: client gets `code = Internal desc = grpc: error while marshaling: proto: Marshal called with nil`

A server bug that used to surface as an error now reaches clients as a successful, zero-valued reply. Either keep the old behavior by returning an error when `!m.ProtoReflect().IsValid()`, or state the change in the release notes and cover it with a test. The `messageV2Of` helper above does not fix this by itself.

**Binary logging drops the payload of v1-only messages** (`internal/binarylog/method_logger.go:242-249`, `282-289`)

Both `ClientMessage.toProto` and `ServerMessage.toProto` now assert the APIv2 `proto.Message`. A v1-only message falls through to the "neither proto.message nor []byte" log line and is recorded empty. The `ClientMessage` probe gives `length=0` at head and `length=3 data=0a0178` at base. `ServerMessage` has the same code (by reading; not probed).

Fixing the codec alone would let these RPCs succeed while their binary logs stay empty. Adapt v1 messages here too, preferably through one helper shared with the codec.

**The invalid-interval error now prints `<nil>`** (`xds/internal/xdsclient/transport/loadreport.go:174-176`)

The `CheckValid()` result is discarded, and `err` still refers to the earlier `stream.Recv()` error, which is nil on this path. Both a missing interval and one with mismatched signs produce `invalid load_reporting_interval: <nil>`. At base the message named the cause, for example `duration: nil Duration`.

```go
if err := rInterval.CheckValid(); err != nil {
	return nil, 0, fmt.Errorf("invalid load_reporting_interval: %v", err)
}
```

No test reaches this branch; the existing tests only send a valid 50ms interval. Add a case for a missing or malformed interval that checks the error text.

**`golang.org/x/tools` is downgraded from v0.17.0 to v0.14.0** (`test/tools/go.mod:7`, `go.sum`)

The protobuf migration only needs `protoc-gen-go` to move to `google.golang.org/protobuf`. This also rolls back the pinned `goimports` that `vet.sh -install` installs, and adds `golang.org/x/sys v0.13.0` as an indirect dependency. It looks like a conflict-resolution accident (the head commit is "resolve conflicts and add changes"), though I can't confirm that. Restore v0.17.0 and re-run `go mod tidy`, or explain the downgrade.

**Consider:** **Out-of-range durations are now accepted and clamped** (`balancer/rls/config.go:310`, `xds/internal/xdsclient/transport/loadreport.go:174-177`)

`ptypes.Duration` rejected values that overflow `time.Duration` (about 292 years). `CheckValid()` allows up to about 10,000 years, and `AsDuration()` saturates. For `seconds: 10000000000`, both the RLS conversion and LRS parsing now return `2562047h47m16.854775807s` with no error, where base returned "out of range". The practical effect is small, but config validation is now looser. If that isn't intended, reject values where `d.AsDuration()` saturates.

`convertDuration` also returns a non-zero value alongside a non-nil error. The conventional form is to check `CheckValid()` first and return `0, err`.

**Optional:** **The test imports `protoimpl`** (`status/status_test.go:412`)

The package documentation says it "should only ever be imported by generated messages" and is outside the compatibility promise. The test uses it to reproduce the exact text of an `anypb` error, so a protobuf upgrade that rewords it would break the test. Assert that `Details()[0]` is an `error` (or matches a substring) instead of building the error with `protoimpl.X.NewError`.

**Consider:** **`ToJSON` now has two nearly identical proto branches** (`internal/pretty/pretty.go:39-61`)

Both now use `protojson` with the same indent (`Multiline` is implied by `Indent`). Generated messages also satisfy the v1 interface, so they take the first branch. One helper that normalizes to APIv2 (`protoadapt.MessageV2Of` for v1 values), followed by a single marshal path, would remove the duplication and this file's `github.com/golang/protobuf` import.

**Optional:** **`WithDetails` now accepts a typed nil detail** (`internal/status/status.go:141`)

`WithDetails((*epb.RetryInfo)(nil))` returned `proto: Marshal called with nil` at base. At head it succeeds and attaches an empty `RetryInfo`. This is an edge case, but it has the same cause as the nil-response change. An explicit validity check would keep the old contract.

**Optional (pre-existing, not introduced here):** **A zero or negative LRS interval would panic** (`xds/internal/xdsclient/transport/loadreport.go:137`)

`time.NewTicker` panics on a non-positive duration. Neither the old `ptypes.Duration` nor `CheckValid()` rejects `0s` or negative values, so a management server sending one would crash the client. This comes from reading the code; I did not run it. It is worth a follow-up, or an `interval <= 0` check while this code is being edited.

**FYI:** **The migration is partial** (`xds/internal/xdsclient/bootstrap/bootstrap.go:32`)

Non-generated code still imports `github.com/golang/protobuf` in `channelz/service`, `credentials/credentials.go`, `internal/pretty` and `bootstrap.go` (`jsonpb`), plus the deliberately old `reflection/grpc_testing_not_regenerate`. No action is needed if these are left for follow-ups.

### The five axes
- **Correctness:** the findings above. The existing tests use generated APIv2 messages, which is why they pass despite the v1 regressions.
- **Readability:** mostly clearer imports and direct `durationpb`, `timestamppb` and `anypb` calls. The `pretty.go` duplication is the exception.
- **Architecture:** `WithDetails` keeping `protoadapt.MessageV1` preserves the public signature. The codec, `Details()` and binary logging need the same v1/v2 adaptation at their boundaries.
- **Security:** I found nothing new. The ticker panic is pre-existing.
- **Performance:** I found no concerns.
- **Size:** 68 files, +165/-174. That is acceptable for a mechanical migration, apart from the unrelated `x/tools` change.

### Verification
- `go test` passed for the root package and the changed packages in the main module, including `./test` and `./test/xds` (packages without test files were only compiled).
- `go vet` on the changed areas and `gofmt -s -l` on the changed Go files reported nothing.
- `examples/route_guide/server` builds.
- Behavior claims marked as probes come from temporary tests added with `go test -overlay` from the work directory. For base comparisons, the overlay swapped in the base version of the relevant source files, with the rest of the tree at head. The clone was not modified.

**Not verified**
- **Condition inversion experiment:** not performed, because the task did not explicitly permit testing a disposable copy. The test gaps noted above come from probes and searching the tests, not mutation results.
- **`test/tools`:** `go list -m` failed offline (`module lookup disabled by GOPROXY=off`), so I did not check the downgraded tool set.
- **Not run:** the full repository suite, `vet.sh`, `staticcheck` and proto regeneration.

### Before merge
Fix the two critical issues and the four required ones (the findings with no prefix), and add v1-only message tests for the codec, `Details()` and binary logging.
