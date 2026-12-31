## Standards

### Documented standards

- **High — `encoding/proto/proto.go:27` breaks legacy RPCs.** `Documentation/versioning.md:18–26` requires backward compatibility in minor releases. Changing the default codec’s import makes both assertions at lines 41 and 49 reject V1 messages without `ProtoReflect`. The same change in `internal/binarylog/method_logger.go:31` makes both loggers record empty payloads for those messages. Accept both interfaces and use `protoadapt.MessageV2Of` for V1 inputs in the codec and loggers.

- **High — `internal/status/status.go:158–163` changes the concrete type of error details.** The compatibility rule in `Documentation/versioning.md:18–26` also covers the `WithDetails` and `Details` round trip described in `Documentation/rpc-errors.md`. Returning the V2 wrapper breaks callers’ type assertions to registered V1-only types. Append `protoadapt.MessageV1Of(detail)` on success. Test the concrete type with a V1-only fixture, which the `protoreflect.ProtoMessage` assertion in `status/status_test.go:359` currently excludes.

- **Low — `test/tools/go.mod:7` and `test/tools/go.sum` change an unrelated tool.** `CONTRIBUTING.md:17–21` asks for one concern per PR. Downgrading `golang.org/x/tools` from `v0.17.0` to `v0.14.0` changes `goimports` alongside the protobuf generator. Keep `v0.17.0` and its checksums unless the migration requires the downgrade.

- **PR history — `CONTRIBUTING.md:57–61` requires clean history and meaningful messages.** Repeated `tidy` and `refactor durationToSecUsec` commits, duplicate migration commits and merge fixes obscure the final change. Consolidate the history before merge.

### Judgment calls

- **Possible Duplicated Code — `internal/pretty/pretty.go:39–61`.** `mm.Marshal(protov1.MessageV2(ee))` and `mm.Marshal(ee)` now use the same serializer, indentation and fallback. Normalize V1 inputs with `protoadapt.MessageV2Of` and share one marshal and fallback path.

- **Possible Duplicated Code and Message Chains — `xds/internal/httpfilter/fault/fault_test.go:509–510,574–575`.** Both tests repeat `lis := resources.Listeners[0].GetApiListener().GetApiListener()` and `lis.UnmarshalTo(hcm)`, tying each test to the fixture’s structure. Extract a test helper that decodes the connection manager.

## Spec

The packet’s stated intent applies to all seven findings.

> The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.

### Partial migration

- **`internal/pretty/pretty.go:41` still calls the legacy package.** The new `protov1.MessageV2(ee)` call keeps a direct dependency on `github.com/golang/protobuf/proto`. The bootstrap parser at `xds/internal/xdsclient/bootstrap/bootstrap.go:473–479` also still uses `jsonpb.Unmarshaler`. Use `protoadapt.MessageV1` and `protoadapt.MessageV2Of` in the formatter and `protojson.UnmarshalOptions{DiscardUnknown: true}` for the bootstrap node.

I treated the remaining channelz imports as deferred because commits `58ad782d` and `f58f647d` explicitly reverted those changes.

### Unrequested change

- **`test/tools/go.mod:7` downgrades `golang.org/x/tools`.** The change from `v0.17.0` to `v0.14.0` also changes the `goimports` version installed by `vet.sh:35–40`, outside the protobuf migration. Keep `v0.17.0` and refresh the checksums.

### Incorrect migrations

- **`encoding/proto/proto.go:27` rejects V1-only requests and responses.** Both `Marshal` and `Unmarshal` now require `ProtoReflect` at lines 41 and 49. The repository’s `SearchRequestV3` in `reflection/grpc_testing_not_regenerate/testv3.go:284–304` fails both operations. Accept V1 and V2 messages and adapt V1 with `protoadapt.MessageV2Of`.

- **`internal/status/status.go:163` exposes the V2 wrapper.** Passing a registered `*SearchRequestV3` to `WithDetails` now returns `*impl.messageIfaceWrapper` from `Details()[0]`, breaking the caller’s assertion to `*SearchRequestV3`. Append `protoadapt.MessageV1Of(detail)` and test the returned concrete type.

- **`internal/binarylog/method_logger.go:31` loses legacy message payloads.** The assertions at lines 242 and 282 skip V1-only messages. For example, `server.go:1470–1472` passes the unary reply itself, so a compatible codec can successfully send a reply while the binary log records zero bytes. Adapt legacy messages before marshaling in both loggers.

- **`xds/internal/xdsclient/transport/loadreport.go:173–177` discards the validation error.** When the interval is missing or malformed, the diagnostic prints `invalid load_reporting_interval: <nil>` because `err` still holds the successful `Recv` result. Use `if err := rInterval.CheckValid(); err != nil` so the diagnostic includes the validation failure.

- **`xds/internal/xdsclient/transport/loadreport.go:177` and `balancer/rls/config.go:310` silently clamp overflowing durations.** `CheckValid` accepts protobuf durations outside Go’s range. A focused check confirmed that `10000000000s` now becomes the maximum `time.Duration` instead of returning an error. A negative overflow can reach `time.NewTicker` at `loadreport.go:137` and panic. Reject durations that cannot round-trip through `time.Duration` and require a positive reporting interval before starting the ticker.

**Verification.** A focused overlay test with `SearchRequestV3` reproduced the codec, logging and status regressions on `review-head` and passed with those three files from `main`. Existing codec, binary logging and status detail tests passed. The sandbox blocked local TCP listeners needed by the broader status and xDS transport tests.

**Summary — Standards** has 6 findings, the worst of which is the default codec breaking legacy RPCs. **Spec** has 7 findings, the worst of which is an overflowing load reporting interval reaching a ticker and causing a panic.
