## Standards

### Documented standards

- **Compatibility violation** — `encoding/proto/proto.go:27`. `Documentation/versioning.md:18–26` requires backward compatibility for stable APIs, and `Documentation/encoding.md:36–37` identifies this as the default codec. The import changes both `v.(proto.Message)` checks at lines 41 and 49 to require `ProtoReflect`. Existing clients and servers using V1-only generated messages can no longer marshal or unmarshal them. Accept V2 messages directly and convert V1 messages with `protoadapt.MessageV2Of` in both paths.

- **Compatibility violation** — `internal/status/status.go:158–163`. The compatibility rule in `Documentation/versioning.md:18–26` covers the public `Status` alias in `status/status.go:45`. `WithDetails` still accepts registered V1-only messages, but `Details()` now returns a V2 wrapper. Existing type switches on the original detail type silently miss it. Append `protoadapt.MessageV1Of(detail)` on successful decoding and test the concrete type returned for a V1-only detail.

- **Scope guideline** — `test/tools/go.mod:7`. `CONTRIBUTING.md:17–21` asks for one concern per PR. Downgrading `golang.org/x/tools` from v0.17.0 to v0.14.0 changes the pinned `goimports` independently of the protobuf generator migration. Keep v0.17.0 and restore its corresponding checksums.

- **Commit history guideline** — `CONTRIBUTING.md:57–61` asks for clean history and meaningful commit messages. The range repeats the migration sequence in `da3facf0` and `47c76efe`, alongside several merges and commits named `tidy`. This makes the substantive changes harder to trace. Consolidate the duplicate sequences and give the remaining commits descriptive subjects.

### Judgment calls

- **Possible Duplicated Code** — `internal/pretty/pretty.go:39–61`. Both branches now use `protojson.MarshalOptions`, `mm.Marshal(...)`, the same `fmt.Sprintf("%+v", ee)` fallback and `return string(ret)`. Formatting changes must be kept in sync. Convert V1 inputs with `protoadapt.MessageV2Of` and use a single protobuf formatting path.

- **Possible Duplicated Code** — `status/status_test.go:444–449` and `internal/testutils/xds/e2e/clientresources.go:130–136`. Both helpers call `anypb.New` and repeat `panic(fmt.Sprintf("anypb.New(%+v) failed: %v", ...))`. Consider a shared test helper in a package that avoids the `status` import cycle.

- **Possible Message Chains and Duplicated Code** — `xds/internal/httpfilter/fault/fault_test.go:508–513,573–578`. Both tests repeat `lis := resources.Listeners[0].GetApiListener().GetApiListener()` and `err := lis.UnmarshalTo(hcm)`. The name `lis` hides that the value is an `Any` containing the connection manager. Extract a test helper that returns the decoded HTTP connection manager.

## Spec

### Incorrect migrations

These five findings apply to the packet’s stated intent, “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **High** — `encoding/proto/proto.go:27` breaks legacy RPCs. The assertions at lines 41 and 49 require `ProtoReflect`. Both codec operations rejected `SearchRequestV3` from `reflection/grpc_testing_not_regenerate/testv3.go:284–304` in the compatibility test. Accept both message interfaces and use `protoadapt.MessageV2Of` for V1 inputs.

- **High** — `internal/status/status.go:158–163` changes the type returned by `Details()`. A registered `*SearchRequestV3` passed to `WithDetails` came back as `*impl.messageIfaceWrapper`, breaking callers’ concrete type assertions. Unwrap successful results with `protoadapt.MessageV1Of` and cover this round trip in the status tests.

- **High** — `xds/internal/xdsclient/transport/loadreport.go:173–177` and `balancer/rls/config.go:310` lose overflow validation. `CheckValid` accepts protobuf durations outside Go’s `time.Duration` range. `AsDuration` saturates those values where `ptypes.Duration` returned an error. A negative overflow can now reach `time.NewTicker` at line 137 and panic. An oversized positive lookup timeout can keep an RLS request pending for centuries. Reject values that cannot round-trip through `durationpb.New(d.AsDuration())` with the same seconds and nanos. Check that the reporting interval is positive before creating the ticker.

- **Medium** — `internal/binarylog/method_logger.go:31` drops V1-only message payloads. The checks at lines 242 and 282 recorded zero bytes for a seven-byte fixture. This affects unary replies even when a compatible custom codec succeeds because `server.go:1470–1472` passes the reply object directly to the logger. Adapt V1 messages before marshaling in both log-entry paths and retain the existing byte-slice handling.

- **Low** — `xds/internal/xdsclient/transport/loadreport.go:174–175` discards the validation error. After `Recv` succeeds, its `err` is nil. A missing or malformed interval therefore produces `invalid load_reporting_interval: <nil>`, hiding the cause. Bind the error with `if err := rInterval.CheckValid(); err != nil` and include it in the returned error.

### Partial migration

Commits `da3facf0` and `47c76efe` ask to “move from github.com/golang/protobuf to google.golang.org/protobuf/proto”.

- **Partial migration** — `internal/pretty/pretty.go:39–41`. The new `protov1.MessageV2(ee)` call still depends on `github.com/golang/protobuf/proto`. Legacy calls also remain in unchanged bootstrap and channelz code, with explicit channelz reverts in the history. Use `protoadapt.MessageV1` and `protoadapt.MessageV2Of` in the changed formatter.

### Scope drift

The packet states, “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **Scope drift** — `test/tools/go.mod:7`. The downgrade from `golang.org/x/tools` v0.17.0 to v0.14.0 changes the `goimports` version installed by `vet.sh:35–40`. The migration calls for changing the protobuf generator dependency. Keep the existing tools version and limit the module changes to the generator migration.

### Verification

A temporary Go overlay using the repository’s legacy `SearchRequestV3` fixture passed with the relevant files from `main` and reproduced the codec, status and binary log regressions on `review-head`. The existing `encoding/proto` and `internal/binarylog` tests passed. The sandbox denied localhost listeners for `Test/StatusDetails`. The remaining `status` tests passed. The checkout was unchanged.

**Standards — 7 findings.** The most serious is the default codec’s backward compatibility break. **Spec — 7 findings.** The most serious is the loss of V1-only RPC support.
