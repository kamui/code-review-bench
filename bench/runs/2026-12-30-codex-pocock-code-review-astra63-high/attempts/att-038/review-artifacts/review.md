## Standards

### Documented standards

- **Backward compatibility** · `encoding/proto/proto.go:27`

  `Documentation/versioning.md:18–26` requires minor releases to preserve compatibility. The default codec documented in `Documentation/encoding.md:36–38` now requires `ProtoReflect` at lines 41 and 49. Both directions reject V1-only generated messages. The same import change at `internal/binarylog/method_logger.go:31` causes both message loggers to record empty payloads for those messages. Accept V2 messages directly and convert V1 messages with `protoadapt.MessageV2Of` in the codec and loggers.

- **Backward compatibility** · `internal/status/status.go:158–163`

  Under the same compatibility rule in `Documentation/versioning.md:18–26`, clients reading details as described in `Documentation/rpc-errors.md:22–28` should still receive the original concrete type. `any.UnmarshalNew()` returns a V2 wrapper for registered V1-only details, breaking existing type assertions. Append `protoadapt.MessageV1Of(detail)` and test a V1-only round trip. The assertions at `status/status_test.go:359` require V2 on both sides.

- **Single concern** · `test/tools/go.mod:7`

  `CONTRIBUTING.md:17–21` asks for one concern per PR. Downgrading `golang.org/x/tools` from v0.17.0 to v0.14.0 changes `goimports` independently of the protobuf migration. Keep v0.17.0 and refresh the tools module checksums.

- **Commit history**

  `CONTRIBUTING.md:57–61` requires a clean history and meaningful messages. Repeated `tidy` commits, duplicate `durationToSecUsec` sequences and merge commits obscure the final changes. Squash the fixups into coherent commits before merging.

### Judgment calls

- **Possible Duplicated Code** · `internal/pretty/pretty.go:39–61`

  `mm.Marshal(protov1.MessageV2(ee))` now repeats the V2 branch’s formatting and error fallback. Convert V1 messages with `protoadapt.MessageV2Of` and share the `protojson` path to remove the remaining legacy import here.

- **Possible Duplicated Code and Message Chains** · `xds/internal/httpfilter/fault/fault_test.go:508–513, 573–578`

  Both tests depend on the same listener layout through `lis := resources.Listeners[0].GetApiListener().GetApiListener()` and repeat `lis.UnmarshalTo(hcm)`. A test helper could handle the lookup and decoding in one place.

- **Possible Duplicated Code** · `status/status_test.go:444–449` and `internal/testutils/xds/e2e/clientresources.go:130–135`

  Both helpers now call `anypb.New` and `panic(fmt.Sprintf("anypb.New(%+v) failed: %v", …))`. Consider a shared test helper with no gRPC dependencies to keep failure handling consistent.

## Spec

The review uses the packet’s migration intent and the explicit commit goals for `main...review-head`. The final diff leaves channelz unchanged.

- **P1 · Default codec rejects legacy RPC messages** · `encoding/proto/proto.go:27`

  The import makes `v.(proto.Message)` at lines 41 and 49 require `ProtoReflect`. V1-only requests and responses such as `reflection/grpc_testing_not_regenerate.SearchRequestV3` fail both marshal and unmarshal. Accept both interfaces, adapt V1 inputs with `protoadapt.MessageV2Of`, and cover both directions with the existing legacy fixture.

  *Intent* — “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **P2 · Status details lose their concrete type** · `internal/status/status.go:158–163` and `status/status_test.go:357–359`

  `WithDetails` accepts a registered V1-only message, but `Details()` returns `*impl.messageIfaceWrapper`. The current test requires both values to implement V2 and misses the failed type assertion. Append `protoadapt.MessageV1Of(detail)` and add a round-trip test in `status_test` that checks the original legacy type.

  *Intent* — “WithDetails taking protoadapt.MessageV1” and “add compatibility test for status”.

- **P2 · Duration overflow goes undetected** · `xds/internal/xdsclient/transport/loadreport.go:173–177` and `balancer/rls/config.go:310`

  `CheckValid` accepts protobuf durations beyond Go’s range. `AsDuration` clamps them where `ptypes.Duration` returned an error. An LRS interval of `-10000000000s` now reaches `time.NewTicker` and panics. An oversized positive RLS timeout silently becomes about 292 years. Reject durations that overflow `time.Duration` in both paths and require a positive LRS interval.

  *Intent* — “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **P3 · Invalid intervals lose the validation error** · `xds/internal/xdsclient/transport/loadreport.go:174–175`

  The code discards the `CheckValid` error and formats `err` from the successful `Recv`, so the diagnostic reads `invalid load_reporting_interval: <nil>`. Bind the validation result with `if err := rInterval.CheckValid(); err != nil`.

  *Intent* — “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **P2 · Binary logs lose legacy payloads** · `internal/binarylog/method_logger.go:31`

  The assertions at lines 242 and 282 skip V1-only messages. The unary server passes `reply` directly at `server.go:1471`, so a legacy reply serialized by a compatible codec still produces an empty log payload. Adapt legacy messages before marshaling in both loggers.

  *Intent* — “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **Partial migration** · `internal/pretty/pretty.go:39–41`

  The new `protojson` call still depends on the old package through `protov1.MessageV2`. Replace the legacy interface and conversion helper with `protoadapt.MessageV1` and `protoadapt.MessageV2Of`.

  *Intent* — “move from github.com/golang/protobuf to google.golang.org/protobuf/proto”.

- **Scope creep** · `test/tools/go.mod:7`

  The unrelated downgrade of `golang.org/x/tools` from v0.17.0 to v0.14.0 changes the `goimports` version installed by `vet.sh`. Keep the version from `main` and regenerate the tools module checksums.

  *Intent* — “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

**Verification.** A temporary Go overlay using `SearchRequestV3` reproduced the codec, status and logging failures on `review-head`. The same check passed with the three affected files from `main`. Existing codec, binary logging and status detail unit tests passed with Go 1.26.5. The sandbox blocked the status integration tests from opening a local TCP listener.

**Summary** · Standards — 7 findings, worst is the default codec’s backward compatibility break. Spec — 7 findings, worst is P1 rejection of V1-only RPC messages.
