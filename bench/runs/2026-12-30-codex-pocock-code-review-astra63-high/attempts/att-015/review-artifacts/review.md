## Standards

### Documented standards

**Highest priority — `encoding/proto/proto.go:27` breaks the default codec for V1 messages.** `Documentation/versioning.md:18–26` requires backward compatibility, and `Documentation/encoding.md:36–38` identifies this codec as the default. The new import makes both `v.(proto.Message)` checks at lines 41 and 49 require `ProtoReflect`. Existing V1-only clients and servers can no longer exchange messages. Accept native V2 messages, adapt V1 inputs with `protoadapt.MessageV2Of` in both directions, and add a V1 round-trip test.

**`internal/status/status.go:158–163` changes the concrete type of status details.** `Documentation/versioning.md:18–26` protects the round trip described in `Documentation/rpc-errors.md:22–28`. Appending `detail` directly exposes a V2 wrapper for registered V1-only messages, breaking callers’ type assertions. Append `protoadapt.MessageV1Of(detail)` and test the concrete type without the V2-only assertions at `status/status_test.go:359`.

**`test/tools/go.mod:7` changes unrelated tooling.** `CONTRIBUTING.md:17–21` asks for a single concern per PR. Downgrading `golang.org/x/tools` from v0.17.0 to v0.14.0 also changes the `goimports` installed by `vet.sh:34–40`. Keep v0.17.0 and refresh the sums.

**Commit history.** `CONTRIBUTING.md:57–61` asks for clean history and meaningful messages. The repeated migration commits `da3facf0` and `47c76efe`, several `tidy` commits, and merge resolutions obscure the changes. Consolidate the history before merging.

### Related correctness findings

**`internal/binarylog/method_logger.go:31` drops V1 payloads.** The new import narrows the `c.Message.(proto.Message)` checks at lines 242 and 282. The logger records zero bytes for a nonempty V1-only message. Apply the same V1/V2 conversion in both logging paths as in the codec.

**`xds/internal/xdsclient/transport/loadreport.go:174–175` loses the validation error.** The code discards the `CheckValid` result and prints the successful receive’s nil error, producing `invalid load_reporting_interval: <nil>`. Bind the error with `if err := rInterval.CheckValid(); err != nil`.

**`balancer/rls/config.go:310` and `xds/internal/xdsclient/transport/loadreport.go:173–177` accept duration overflow.** `AsDuration()` clamps values that `ptypes.Duration` rejected. Positive overflow can effectively suspend load reports. Negative overflow can now reach `time.NewTicker` at line 137 and panic. Check that the value fits in `time.Duration` and require a positive load reporting interval.

### Judgement calls

**Possible Duplicated Code — `internal/pretty/pretty.go:39–61`.** `mm.Marshal(protov1.MessageV2(ee))` and `mm.Marshal(ee)` now duplicate JSON encoding, fallback handling and conversion to a string. Adapt V1 once with `protoadapt.MessageV2Of` and share the encoder.

**Possible Duplicated Code and Message Chains — `xds/internal/httpfilter/fault/fault_test.go:509–510,574–575`.** Both tests depend on the same nested listener layout through `lis := resources.Listeners[0].GetApiListener().GetApiListener()` followed by `err := lis.UnmarshalTo(hcm)`. Move the traversal and decoding into one test helper.

**Possible Duplicated Code — `status/status_test.go:444–449` and `internal/testutils/xds/e2e/clientresources.go:130–135`.** Both helpers maintain the same `anypb.New` call and `panic(fmt.Sprintf("anypb.New(%+v) failed: %v", …))` error path. Share a `MustMarshalAny` helper.

## Spec

I used the packet’s migration intent and the matching commit message. I treated Channelz as an exception because the commit list explicitly reverts those changes.

**Partial migration — `internal/pretty/pretty.go:27,39–41`.** “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.” The new `protov1.MessageV2` call keeps a dependency on the legacy runtime. `xds/internal/xdsclient/bootstrap/bootstrap.go:473–479` also still uses `jsonpb`. Use `protoadapt.MessageV1` and `protoadapt.MessageV2Of` in the printer and preserve unknown-field handling when migrating the bootstrap decoder to `protojson`.

**Unrelated change — `test/tools/go.mod:7`.** “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.” The `x/tools` downgrade changes the version of `goimports` installed by `vet.sh:36–38`. Retain v0.17.0 when switching the protobuf generator.

**High — `encoding/proto/proto.go:27`.** “move from github.com/golang/protobuf to google.golang.org/protobuf/proto” The new `proto.Message` assertions at lines 41 and 49 reject the repository’s V1-only `SearchRequestV3` on both marshal and unmarshal. RPCs using these messages fail before reaching the handler. Accept both interfaces and adapt V1 with `protoadapt.MessageV2Of`.

**High — `internal/status/status.go:163`.** “move from github.com/golang/protobuf to google.golang.org/protobuf/proto” After `WithDetails`, `Details()` returned `*impl.messageIfaceWrapper` instead of `*grpc_testing_not_regenerate.SearchRequestV3`. Callers can no longer assert the registered detail type. Append `protoadapt.MessageV1Of(detail)` and cover a V1-only detail in `status/status_test.go:359`.

**Medium — `internal/binarylog/method_logger.go:31`.** “move from github.com/golang/protobuf to google.golang.org/protobuf/proto” `server.go:1470–1475` logs the raw unary reply. Even when a compatible codec sends it successfully, a V1-only reply fails the new type check and produces an empty log payload. Adapt V1 messages before marshaling at lines 242 and 282.

**Medium — `balancer/rls/config.go:310` and `xds/internal/xdsclient/transport/loadreport.go:173–177`.** “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.” Both paths now accept `10000000000s` and clamp it to the maximum Go duration. `CheckValid()` only checks the protobuf range. Negative overflow can reach `time.NewTicker` and panic. Reject values outside Go’s duration range and nonpositive load reporting intervals.

**Low — `xds/internal/xdsclient/transport/loadreport.go:174–175`.** “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.” A missing reporting interval now yields `invalid load_reporting_interval: <nil>` because the code formats the previous receive error. Use `if err := rInterval.CheckValid(); err != nil` to report the validation failure.

**Verification.** Focused Go overlay tests reproduced the codec, status, binary logging and duration regressions on `review-head` and passed with the affected files from `main`. Existing codec and binary logging tests passed. The sandbox blocked local TCP listeners for `Test/StatusDetails`. The remaining status tests passed.

**Summary — Standards** 10 findings, worst is the default codec breaking V1 compatibility. **Spec** 7 findings, worst is the migration rejecting V1-only RPC messages.
