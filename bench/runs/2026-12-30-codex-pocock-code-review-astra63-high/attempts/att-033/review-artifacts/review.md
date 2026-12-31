## Standards

### Documented concerns

**High — `encoding/proto/proto.go:27`** — [Documentation/versioning.md:18–26](Documentation/versioning.md#L18) promises backward compatibility in minor releases. [Documentation/encoding.md:36–37](Documentation/encoding.md#L36) identifies this as the default RPC codec. The new import makes `v.(proto.Message)` at lines 41 and 49 require `ProtoReflect`. Both sending and receiving fail for V1-only generated messages. Accept both message interfaces and convert V1 inputs with `protoadapt.MessageV2Of` before marshaling or unmarshaling.

**High — `internal/status/status.go:158–163`** — The [minor-release compatibility rule](Documentation/versioning.md#L18) applies to the public `Status` alias at `status/status.go:45`. [Documentation/rpc-errors.md:24–28](Documentation/rpc-errors.md#L24) describes reading back `WithDetails` attachments. `details = append(details, detail)` now exposes a V2 wrapper for registered V1-only messages, breaking callers’ type assertions. Append `protoadapt.MessageV1Of(detail)` and add a V1-only round-trip test. The assertions at `status/status_test.go:359` require both values to implement `ProtoReflect`.

**Medium — `test/tools/go.mod:7` and `test/tools/go.sum:10–14`** — [CONTRIBUTING.md:17–21](CONTRIBUTING.md#L17) asks for one concern per PR. Downgrading `golang.org/x/tools` from v0.17.0 to v0.14.0 also changes the pinned `goimports` version. This is a scope judgment. Keep v0.17.0 and refresh the checksums, or justify the downgrade separately.

**Low — PR history** — [CONTRIBUTING.md:57–61](CONTRIBUTING.md#L57) asks for a clean history and meaningful commit messages. The repeated `tidy` commits `60e45edc` and `9b220f90`, duplicate `Simplify CheckValid` commits `fa6e9304` and `9c948d08`, and repeated merges obscure the migration. Consolidate the history before merging.

### Judgment calls

**Possible Duplicated Code — `internal/pretty/pretty.go:39–61`** — `mm.Marshal(protov1.MessageV2(ee))` and `mm.Marshal(ee)` now duplicate protobuf JSON formatting and error handling. Normalize the input and share one marshal path to keep the options and fallback aligned.

**Possible Duplicated Code and Message Chains — `xds/internal/httpfilter/fault/fault_test.go:509–510,574–575`** — Both tests repeat `lis := resources.Listeners[0].GetApiListener().GetApiListener()` and `err := lis.UnmarshalTo(hcm)`, tying each test to the fixture structure. Use a test helper that returns the decoded connection manager and handles decoding failures.

**Possible Duplicated Code — `status/status_test.go:444–449` and `internal/testutils/xds/e2e/clientresources.go:130–135`** — Both helpers now call `anypb.New` and repeat `panic(fmt.Sprintf("anypb.New(%+v) failed: %v", …))`. Share a test helper in a package independent of `status` to keep failure handling consistent.

**Possible Duplicated Code — `xds/internal/httpfilter/fault/fault.go:89`, `xds/internal/httpfilter/rbac/rbac.go:149,164`, `xds/internal/httpfilter/router/router.go:62` and `xds/internal/clusterspecifier/rls/rls.go:74`** — The parsers repeat the `cfg.(*anypb.Any)` check and `if err := any.UnmarshalTo(msg); err != nil` pattern with different destinations. A shared decoder could centralize validation while preserving each caller’s error context.

**Possible Duplicated Code — `xds/internal/xdsclient/xdsresource/unmarshal_lds.go:123–136` and `xds/internal/xdsclient/xdsresource/unmarshal_lds_test.go:1829–1843`** — Both `TypedStruct` branches repeat `if err := config.UnmarshalTo(s); err != nil` and `return s, s.GetTypeUrl(), nil`. Both fixtures repeat `"foo": {Kind: &structpb.Value_StringValue{StringValue: "bar"}}`. Select the destination by version and decode once. Build both fixture payloads with one helper to keep the cases equivalent.

## Spec

The packet gives one requirement for all seven findings. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

**Partial migration — `internal/pretty/pretty.go:27,39–41`** — The new JSON path still calls `protov1.MessageV2` from `github.com/golang/protobuf`. Other handwritten uses remain at `credentials/credentials.go:31,290`, `xds/internal/xdsclient/bootstrap/bootstrap.go:473–478`, `channelz/service/service.go:26–27,85` and `channelz/service/func_linux.go:24–25,32`. Use `protoadapt.MessageV1` and `protoadapt.MessageV2Of` in the formatter. Migrate the remaining handwritten uses or document exceptions, particularly the explicit channelz reverts. Keep the generated reflection fixture for compatibility testing.

**Scope — `test/tools/go.mod:7`** — The commit’s stated goal is “move from github.com/golang/protobuf to google.golang.org/protobuf/proto”. The unrelated `golang.org/x/tools` downgrade also rolls `goimports` back from v0.17.0 to v0.14.0. Retain v0.17.0 and refresh the checksums.

**Default codec rejects legacy messages — `encoding/proto/proto.go:27,41,49`** — The new `proto.Message` assertions require `ProtoReflect`. With `SearchRequestV3` from `reflection/grpc_testing_not_regenerate/testv3.go:284–291`, both `Marshal` and `Unmarshal` returned `want proto.Message`. Existing RPCs using these generated types fail in either direction. Accept V2 messages directly and adapt V1 messages with `protoadapt.MessageV2Of` in both methods.

**Status details change concrete type — `internal/status/status.go:158–163`** — `WithDetails` still accepts a registered V1-only `*SearchRequestV3`, but `Details()` returned `*impl.messageIfaceWrapper` from `UnmarshalNew`. Clients checking for the generated type now miss the detail. Convert decoded values with `protoadapt.MessageV1Of` and test that the original concrete type survives the round trip.

**Binary logs lose legacy payloads — `internal/binarylog/method_logger.go:242,282`** — Both message loggers recorded zero bytes for a five-byte V1-only message. The new type checks skip marshaling. `server.go:1470–1472` passes the unary reply object directly, so this also affects successful calls using a V1-capable codec. Adapt V1 messages before marshaling in both branches and preserve the existing `[]byte` path.

**Missing interval diagnostics — `xds/internal/xdsclient/transport/loadreport.go:174–175`** — The code discards the `CheckValid` error and formats the nil error from the successful `Recv`. A missing or invalid interval now produces `invalid load_reporting_interval: <nil>`. Bind the validation error with `if err := rInterval.CheckValid(); err != nil` and return it in the diagnostic.

**Duration overflow goes undetected — `balancer/rls/config.go:310` and `xds/internal/xdsclient/transport/loadreport.go:177`** — `CheckValid` accepts protobuf durations outside Go’s range. `AsDuration` clamps them where `ptypes.Duration` returned an error. The RLS check accepted `10000000000s` as the maximum `time.Duration`. In load reporting, `-10000000000s` becomes the minimum duration and reaches `time.NewTicker` at `loadreport.go:137`, which panics on nonpositive intervals. Reject durations that cannot be represented exactly at both conversion sites. Also reject nonpositive load-reporting intervals before starting the ticker.

### Verification

The Go launcher initially tried a blocked toolchain lookup. I pinned the installed Go version and enabled offline mode for the tests. Focused Go overlay checks for the legacy codec, status details, binary logging and RLS duration overflow passed on `main` and failed on `review-head`. Existing focused codec, logging, status and RLS parsing tests passed on `review-head`. The sandbox blocked eight RLS configuration-update tests from opening local listeners.

**Summary** — Standards had 9 findings, led by the default codec’s backward compatibility break. Spec had 7 findings, led by failed sends and receives for V1-only RPCs.
