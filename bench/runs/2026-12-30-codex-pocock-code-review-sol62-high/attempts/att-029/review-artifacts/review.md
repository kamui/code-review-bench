## Standards

- **Documented breach — commit history.** `CONTRIBUTING.md:57` requires clean history and meaningful messages. The range repeats the migration (`47c76efe`, `da3facf0`) and duration refactors (`28634a49`, `304731b6`). Messages such as `f0482839 tidy` and `b8374114 resolve conflicts and add changes` obscure what changed. Squash the repeated sequences and describe the resulting changes.

- **Scope concern — `test/tools/go.mod:7` and `test/tools/go.sum:9–14`.** `CONTRIBUTING.md:17–20` asks for a single concern. Switching the generator import leaves the separate `golang.org/x/tools` downgrade from v0.17.0 to v0.14.0 unexplained. Keep the existing pin or split out the downgrade.

- **Possible Duplicated Code and Shotgun Surgery — `internal/pretty/pretty.go:39–61`.** `mm.Marshal(protov1.MessageV2(ee))` and `mm.Marshal(ee)` now duplicate indentation, fallback handling and string conversion. Normalize V1 inputs with `protoadapt.MessageV2Of` and share the marshal path to remove the legacy import at line 27.

- **Possible Duplicated Code, Message Chains and Mysterious Name — `xds/internal/httpfilter/fault/fault_test.go:508–513, 573–578`.** Both tests repeat `lis := resources.Listeners[0].GetApiListener().GetApiListener()` and `err := lis.UnmarshalTo(hcm)` with identical failure handling. `lis` holds an `Any` containing an HTTP connection manager. Extract a helper returning the decoded manager.

- **Possible Duplicated Code — test helpers and listener decoding.** `internal/testutils/xds/e2e/clientresources.go:130–136` and `status/status_test.go:444–450` both call `anypb.New` and panic with `"anypb.New(%+v) failed: %v"`. `xds/internal/xdsclient/xdsresource/unmarshal_lds.go:123–136` repeats `config.UnmarshalTo(s)` and `return s, s.GetTypeUrl(), nil` for both TypedStruct versions. `unmarshal_lds_test.go:1829–1832, 1839–1842` repeats `"foo": {Kind: &structpb.Value_StringValue{StringValue: "bar"}}`. Share a `MustMarshalAny` helper in `internal/testutils` and consider common decoding and fixture helpers when revisiting the existing duplicates.

- **Possible Mysterious Name — `xds/internal/xdsclient/transport/loadreport.go:173–177`.** `rInterval := resp.GetLoadReportingInterval()` obscures what the interval measures. `if rInterval.CheckValid() != nil` also drops the validation error and line 175 prints the successful receive’s nil `err`. Use `reportInterval` and bind `if err := reportInterval.CheckValid(); err != nil` to preserve the diagnostic.

## Spec

- **The default codec rejects V1-only RPC messages — `encoding/proto/proto.go:27`.** The import changes the assertions at lines 41 and 49 to require `ProtoReflect`. Older generated types such as `reflection/grpc_testing_not_regenerate.SearchRequestV3` fail both marshal and unmarshal, breaking RPCs. Accept V1 messages through `protoadapt.MessageV2Of` and pass V2 messages through directly. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **Legacy status details lose their concrete type — `internal/status/status.go:163`.** `Details()` appends the V2 wrapper returned by `UnmarshalNew()` for registered V1-only messages. Callers asserting the original pointer type will fail. `status/status_test.go:359` assumes every detail implements V2 and misses this case. Unwrap with `protoadapt.MessageV1Of(detail)` and test a V1-only round trip. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **Invalid load reporting intervals produce a misleading error — `xds/internal/xdsclient/transport/loadreport.go:174`.** The code discards the validation error and prints the successful `Recv()` error, yielding `invalid load_reporting_interval: <nil>`. Bind `err := rInterval.CheckValid()` in the condition. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **The migration is partial — `xds/internal/xdsclient/bootstrap/bootstrap.go:473`.** Production code still uses `jsonpb.Unmarshaler` here, `ptypes.TimestampProto` at `channelz/service/service.go:85` and eight further sites, and `ptypes.DurationProto` at `channelz/service/func_linux.go:32`. Migrate these calls and replace the legacy adapter at `internal/pretty/pretty.go:41` with `protoadapt.MessageV2Of`. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **Unrelated tooling downgrade — `test/tools/go.mod:7`.** Downgrading `golang.org/x/tools` from v0.17.0 to v0.14.0 changes the `goimports` version used by `vet.sh:114`. Keep the existing version while switching the generator import. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **Binary logging drops V1-only payloads — `internal/binarylog/method_logger.go:31`.** The checks at lines 242 and 282 now reject V1-only messages. With a codec that accepts these messages, binary logging records empty payloads for nonempty requests and responses. Adapt V1 messages before marshaling in both paths. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

Focused Go tests were inconclusive because the sandbox denied local TCP listeners in `status`, `balancer/rls` and `xds/internal/xdsclient/transport`.

Standards — 6 findings, worst is the repeated and unclear commit history. Spec — 6 findings, worst is the default codec rejecting V1-only RPC messages.
