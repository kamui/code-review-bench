## Standards

- **Documented violation** — `CONTRIBUTING.md:57` requires a clean commit history and meaningful messages. The 37 commits include duplicate migration sequences (`da3facf0` and `47c76efe`), five merge commits and vague subjects such as `b8374114 resolve conflicts and add changes`. Squash the duplicate sequences and describe the resulting changes in the commit subjects.

- **Possible Duplicated Code, Message Chains and Mysterious Name** — `xds/internal/httpfilter/fault/fault_test.go:509–510,574–575`. Both tests decode the same manager with `lis := resources.Listeners[0].GetApiListener().GetApiListener()` and `err := lis.UnmarshalTo(hcm)`. `lis` holds an `Any`. Extract a test helper that returns the decoded manager.

- **Possible Duplicated Code** — `xds/internal/xdsclient/xdsresource/unmarshal_lds_test.go:1829–1833,1839–1843`. Both `TypedStruct` fixtures construct `"foo": {Kind: &structpb.Value_StringValue{StringValue: "bar"}}`. A fixture factory could return a fresh `*structpb.Struct` for each.

- **Possible Duplicated Code** — `xds/internal/xdsclient/xdsresource/unmarshal_lds.go:123–136`. Both `TypedStruct` branches repeat `if err := config.UnmarshalTo(s); err != nil` with identical error handling. Select the concrete type in the switch and share decoding through an interface embedding `proto.Message` and `GetTypeUrl() string`.

## Spec

- **Incorrect migration** — `xds/internal/xdsclient/transport/loadreport.go:174–175`. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.” The code discards the error from `CheckValid()` and prints the nil error left by a successful `Recv()` instead. An invalid interval produces `invalid load_reporting_interval: <nil>`. Bind `if err := rInterval.CheckValid(); err != nil` to return the validation reason.

- **Compatibility regression** — `internal/status/status.go:163`. “WithDetails taking protoadapt.MessageV1”. For registered V1-only details, `Details()` now returns the V2 wrapper. Callers asserting the original concrete type fail after a `WithDetails` round trip. Append `protoadapt.MessageV1Of(detail)` to restore the previous behavior.

- **Partial migration** — `internal/pretty/pretty.go:27,39–41` and `credentials/credentials.go:31,290`. “move from github.com/golang/protobuf to google.golang.org/protobuf/proto”. The JSON formatter still uses the old package for V1 detection and conversion, and `credentials` still imports its message interface. Use `protoadapt.MessageV1` for both interfaces and `protoadapt.MessageV2Of` for conversion.

- **Scope creep** — `test/tools/go.mod:7`. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.” Downgrading `golang.org/x/tools` from v0.17.0 to v0.14.0 changes the `goimports` version used by `test/tools/tools.go:30` independently of protobuf. Keep v0.17.0 and refresh the corresponding checksums.

- **High — Default codec rejects legacy messages** — `encoding/proto/proto.go:27,41,49`. “move from github.com/golang/protobuf to google.golang.org/protobuf/proto”. Both type assertions now require `ProtoReflect`. V1-only requests and responses such as `SearchRequestV3` in `reflection/grpc_testing_not_regenerate/testv3.go:284` fail before marshaling or unmarshaling. Accept both interfaces and convert V1 messages with `protoadapt.MessageV2Of` in both paths.

- **Medium — Binary logs lose legacy payloads** — `internal/binarylog/method_logger.go:31,242,282`. “move from github.com/golang/protobuf to google.golang.org/protobuf/proto”. When a custom codec handles V1-only messages, both logging paths fail the V2 type assertion and record zero-length payloads. Adapt V1 messages before marshaling them for the log.

- **Partial coverage** — `xds/internal/xdsclient/bootstrap/bootstrap.go:473–478`, `channelz/service/service.go:85–94` and `channelz/service/func_linux.go:32`. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.” Bootstrap still uses `jsonpb`, and channelz still uses `ptypes` for timestamps and durations. These files have no net diff against `main`. The explicit channelz reverts leave its inclusion in the migration unclear.

Standards — 4 findings, worst is the duplicated commit history. Spec — 7 findings, worst is the default codec rejecting V1-only RPC messages.
