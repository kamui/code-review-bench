# Review: grpc/grpc-go#6919, migrate to google.golang.org/protobuf

**Verdict: Request changes.** Most of the migration is a clean mechanical swap. However, it drops support for v1-only protobuf messages in three places, including the default codec, so RPCs that work today would fail at runtime. It also breaks one error message and reverts an unrelated dependency update.

**Reviewed ref:** `b8374114d485b6957b15d8769d7d5d96ddeaafc6` (`review-head`) against merge-base `5051eeae537cb2839dd499e1a63a141098a3a03a` (`main`). The checkout was clean and on this ref before I ran anything. The change covers 68 files, +165/−174.

## Findings

All of the required items below are regressions from this change; none exist on the base.

### Must fix before merge

**Critical:** `encoding/proto/proto.go:41-52`: the default codec now rejects messages that only implement the v1 API.

`proto.Message` in these assertions used to be the `github.com/golang/protobuf` interface (`Reset`/`String`/`ProtoMessage`). It is now the v2 interface, which requires `ProtoReflect`. Code generated before the v2 API, and other v1-only messages, no longer satisfies it. Every RPC using such a type fails at runtime with an `Internal` error, and nothing breaks at compile time.

I confirmed this with the repo's own v1-only type, `grpc_testing_not_regenerate.SearchRequestV3`:
- Base: marshals to `"\n\x01q"` and unmarshals correctly.
- Head: `failed to marshal, message is *grpc_testing_not_regenerate.SearchRequestV3, want proto.Message`. Unmarshal fails the same way.

Fix: accept both APIs. Switch on `protoadapt.MessageV1` (convert with `protoadapt.MessageV2Of`) and `protoadapt.MessageV2`, and return the error only when neither matches. I ran this version and both directions work again. Please also add a codec round-trip test using a v1-only message; the existing tests pass with this break in place.

---

`internal/status/status.go:158-163`: `Status.Details()` no longer returns the original Go type for v1-only details.

The old `DynamicAny` path converted the decoded message back with `proto.MessageV1`. `any.UnmarshalNew()` returns the v2 view, which for a v1-only registered type is an internal protobuf wrapper. Callers who do `switch d := detail.(type) { case *mypb.MyDetail: ... }` silently stop matching.

Confirmed by round-tripping `SearchRequestV3` through `WithDetails` and `Details`:
- Base: `*grpc_testing_not_regenerate.SearchRequestV3`
- Head: `*impl.messageIfaceWrapper`, and the type assertion fails.

`WithDetails` still accepts v1 messages, so the two methods no longer round-trip.

Fix: `details = append(details, protoadapt.MessageV1Of(detail))`. With that change the original type comes back and `./status` still passes. `TestStatus_ErrorDetails` misses this because it only uses v2-capable messages and compares them through `ProtoMessage`; add a v1-only case that asserts the concrete type.

---

`internal/binarylog/method_logger.go:242` (and `:282`): binary logs lose the payload of v1-only messages.

This is the same interface narrowing as in the codec. A v1-only message now falls through to the "neither proto.message nor []byte" branch, so the entry is written with an empty body and only an info-level log line. For the same `SearchRequestV3` message, base records `length:3 data:"\n\x01q"` and head records an empty message.

Fixing the codec does not fix this, because the assertion here is separate. Handle `protoadapt.MessageV1` in both `toProto` methods, ideally through one small shared helper, and cover it in `method_logger_test.go`.

---

`xds/internal/xdsclient/transport/loadreport.go:174-176`: the validation error is discarded and the message prints `<nil>`.

`rInterval.CheckValid()` is compared to nil but never assigned. The `err` being formatted is the one from `stream.Recv()`, which is always nil at this point. For a missing or malformed interval:
- Base: `invalid load_reporting_interval: duration: nil Duration`
- Head: `invalid load_reporting_interval: <nil>`

The stream is still rejected, but the logged warning no longer says why.

Fix: `if err := rInterval.CheckValid(); err != nil { ... }`.

---

`test/tools/go.mod:7`: this downgrades `golang.org/x/tools` from v0.17.0 to v0.14.0.

The merge-base commit (#6939) had just raised it to v0.17.0. The downgrade is unrelated to the protobuf migration and looks like a conflict resolved to the branch's older copy. It also changes the pinned `goimports` that `vet.sh -install` builds, and brings back `golang.org/x/sys v0.13.0` as an indirect requirement.

Fix: start from `main`'s `go.mod` and `go.sum`, replace only the `github.com/golang/protobuf` requirement with `google.golang.org/protobuf v1.32.0`, then run `go mod tidy`.

### Not blocking

**Consider:** `encoding/proto/proto.go:45`: a handler that returns `nil, nil` now succeeds with an empty message.

The v1 `proto.Marshal` returned an error for a typed nil pointer. The v2 version returns empty bytes and no error. I checked this end to end with an `EmptyCall` handler returning `nil, nil`:
- Base: the client gets `Internal: ... proto: Marshal called with nil`.
- Head: the client gets an empty reply and a nil error.

This can hide a server bug that used to be loud. If the new behavior is intended, mention it in the release notes and pin it with a test. Otherwise, reject messages where `!vv.ProtoReflect().IsValid()`.

---

**Optional:** `internal/pretty/pretty.go:39-61`: the v1 and v2 branches now do the same thing.

Both marshal with `protojson` and fall back to `%+v`. Convert v1 messages with `protoadapt.MessageV2Of` first, then keep a single marshal path. That removes a branch and this file's `github.com/golang/protobuf` import.

---

**FYI** `channelz/service/service.go:26`: the migration is partial.

Non-generated code still imports `github.com/golang/protobuf` in `channelz/service` (including `func_linux.go` and tests), `xds/internal/xdsclient/bootstrap/bootstrap.go:32` (`jsonpb`), `credentials/credentials.go:31` and `internal/pretty/pretty.go:27`. The commit log shows channelz was reverted on purpose. The root `go.mod` therefore still needs the old module as a direct dependency, so the PR description should say what is left.

## Five-axis summary

- **Correctness:** the problems are all at boundaries where user-supplied messages enter as `any` or leave as details. The internal xDS `Any` conversions (`UnmarshalTo`, `MessageIs`) are equivalent to the old calls for the cases I checked.
- **Readability:** import changes are consistent. `internal/pretty` can be simplified.
- **Architecture:** `WithDetails` keeps its public signature, since `protoadapt.MessageV1` is the same type as the old `proto.Message`. v1 compatibility should be handled the same way in the codec, status details and binary logging.
- **Security:** no new exposure found. Lost binary-log payloads matter if those logs are used for auditing.
- **Performance:** no concerns from reading the code. I did not run benchmarks.
- **Size:** acceptable for a mostly mechanical change, but the codec and status changes alter behavior and would have been easier to review separately.

## Verification

- **Build and vet:** `go build ./...` passes in the root module, and the `route_guide` server example builds. `go vet` passes on the touched packages I ran it on, and `gofmt -s` is clean on changed files.
- **Tests:** all passed. I ran the touched packages for encoding, status, binary logging, transport, RLS, grpclb, xDS client, resolver and filters, CSDS, ORCA, RBAC, stats, ALTS and reflection. I ran only selected tests in the root package, `./test` and `./test/xds`.
- **Base/head comparison:** I ran the same probe tests on head and with the base versions of the affected files swapped in through Go overlays. The before/after results above come from those runs.
- **Considered and dropped:** durations between about 292 and 10,000 years are now capped instead of rejected in the RLS and LRS parsing. I found no practical impact.

**Limitations**
- I did not run the condition-inversion experiment, because the task does not explicitly permit mutation testing on a disposable copy. The probes show the missing v1-only coverage directly.
- I did not run the full test suite or `vet.sh`, which are outside the allowance or need network access. The `test/tools` module could not be resolved offline, so that finding comes from the diff and history.
- Building the example left a `server` binary in `examples/`. I removed it, and the clone is clean with an unchanged tree.

## Merge recommendation

- [ ] Approve
- [x] **Request changes:** fix the five required items and add v1-only tests for the codec, status details and binary logging.
