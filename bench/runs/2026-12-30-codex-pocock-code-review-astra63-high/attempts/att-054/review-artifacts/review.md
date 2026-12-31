## Standards

### Documented rules

**High — `encoding/proto/proto.go:27`**. `Documentation/versioning.md:18–26` protects backward compatibility, and `Documentation/encoding.md:36–37` identifies this as the default RPC codec. The new import makes both `v.(proto.Message)` checks at lines 41 and 49 require `ProtoReflect`. Older generated clients still compile, but the codec rejects their messages on both marshal and unmarshal. Accept native V2 messages and adapt V1 messages with `protoadapt.MessageV2Of` in both directions. Test a round trip with `SearchRequestV3` from `reflection/grpc_testing_not_regenerate/testv3.go`.

**High — `internal/status/status.go:158–163`**. `Documentation/versioning.md:18–26` protects callers that rely on the concrete types returned by `Status.Details()`. `any.UnmarshalNew()` returns a V2 wrapper for a registered V1-only message. Appending that wrapper breaks type assertions to the original message type. Append `protoadapt.MessageV1Of(detail)` on success and test the concrete type in an external `status_test` round trip. The comparison at `status/status_test.go:359` assumes both values implement V2.

**Low — `test/tools/go.mod:7` and `test/tools/go.sum`**. `CONTRIBUTING.md:17–21` asks for one concern per PR. Downgrading `golang.org/x/tools` from `v0.17.0` to `v0.14.0` changes the `goimports` version used by `vet.sh:38` independently of the protobuf generator migration. Retain `v0.17.0` and refresh the sums.

### Judgment calls

**Possible Duplicated Code — `internal/pretty/pretty.go:39–61`**. Both protobuf branches now marshal indented JSON with `protojson` and repeat `return fmt.Sprintf("%+v", ee)` on failure. Convert V1 input with `protoadapt.MessageV2Of` and share the marshal and fallback logic.

**Possible Duplicated Code / Message Chains — `xds/internal/httpfilter/fault/fault_test.go:508–513,573–578`**. Both tests repeat `lis := resources.Listeners[0].GetApiListener().GetApiListener()` and `err := lis.UnmarshalTo(hcm)`, coupling them to the same listener structure. Extract a test helper to retrieve and decode the HTTP connection manager.

## Spec

> The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.

**High — `encoding/proto/proto.go:27` — The default codec breaks existing RPCs.** `SearchRequestV3` implements only V1. Both `Marshal` and `Unmarshal` now reject it with `want proto.Message`. Adapt `protoadapt.MessageV1` with `protoadapt.MessageV2Of` and continue accepting native V2 messages.

**High — `internal/status/status.go:163`**. The commits call for “WithDetails taking protoadapt.MessageV1” and “add compatibility test for status”. `WithDetails` accepts `*SearchRequestV3`, but `Details()` returns `*impl.messageIfaceWrapper`. The test at `status/status_test.go:359` uses only dual-interface messages and would panic on a V1-only input. Append `protoadapt.MessageV1Of(detail)` after decoding and verify the original concrete type and fields with a registered V1-only fixture.

**`internal/binarylog/method_logger.go:31` — Legacy replies lose their binary log payload.** The new `proto.Message` import narrows the checks at lines 242 and 282. `server.go:1470` passes the unary reply as an object, so a V1-only reply produces an empty log entry even when a compatible codec sends it successfully. Adapt V1 messages before marshaling and preserve the V2 and `[]byte` paths.

**`xds/internal/xdsclient/transport/loadreport.go:174–177` and `balancer/rls/config.go:310` — Duration conversion changes validation.** The new condition discards the `CheckValid()` error, so an invalid load interval reports `<nil>` from the successful `Recv`. Both sites also accept protobuf durations outside Go’s range. `AsDuration()` saturates on overflow, where `ptypes.Duration` returned an error. A negative overflow can now reach `time.NewTicker` at line 137 and panic. Bind `err := rInterval.CheckValid()` in the condition, reject unrepresentable durations at both sites, and require a positive reporting interval before starting the ticker.

**`internal/pretty/pretty.go:41` — The migration is incomplete.** `ToJSON` still calls `protov1.MessageV2` from `github.com/golang/protobuf/proto`. Use `protoadapt.MessageV1` and `protoadapt.MessageV2Of` to remove the legacy import.

**`test/tools/go.mod:7` — The tool downgrade is unrelated.** Changing `golang.org/x/tools` from `v0.17.0` to `v0.14.0` also changes `goimports`. Restore `v0.17.0` and its corresponding checksums.

**Verification.** A temporary Go overlay using the repository’s `SearchRequestV3` fixture passed with the codec, status, and binary logger implementations from `main`. On `review-head`, it reproduced both codec failures, the wrapped detail, and the empty log payload. Focused codec, binary logging, status, and RLS configuration unit tests passed. The sandbox blocked localhost listeners for additional status and RLS integration tests.

**Standards — 5 findings.** The most serious is the default codec rejecting legacy generated RPCs. **Spec — 6 findings.** The most serious is the loss of V1 support in both codec operations.
