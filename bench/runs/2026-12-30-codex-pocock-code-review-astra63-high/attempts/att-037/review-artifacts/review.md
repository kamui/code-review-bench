## Standards

### Documented standards

- **`encoding/proto/proto.go:27` — Preserve legacy messages in the default codec.** `Documentation/versioning.md:18–26` requires backward compatibility for minor releases. The default codec documented in `Documentation/encoding.md:36–37` now requires `ProtoReflect` at lines 41 and 49. Older generated clients can no longer send or receive messages. Accept v2 messages directly and convert v1 messages with `protoadapt.MessageV2Of` in both paths.

- **`internal/status/status.go:163` — Preserve the concrete type of status details.** The compatibility rule in `Documentation/versioning.md:18–26` covers the public `Status` alias in `status/status.go:45`. For a registered v1-only detail, `Details()` exposes the v2 wrapper, breaking callers’ type assertions. Append `protoadapt.MessageV1Of(detail)` and test a round trip with the legacy `SearchRequestV3` registered in `reflection/grpc_testing_not_regenerate/testv3.go:304`.

- **`test/tools/go.mod:7` — Keep the tooling change focused.** `CONTRIBUTING.md:17–21` asks for one concern per PR. Downgrading `golang.org/x/tools` from `v0.17.0` to `v0.14.0` independently changes the `goimports` installed by `vet.sh:38`. Retain the existing `x/tools` pin.

- **PR history — Consolidate duplicate commits.** `CONTRIBUTING.md:57–61` calls for clean history and meaningful subjects. The repeated `tidy` commits (`9b220f90`, `60e45edc`) and parallel migration sequences (`da3facf0`, `47c76efe`) make the change harder to trace. Consolidate the duplicated sequences before merging.

### Judgment calls

- **`internal/pretty/pretty.go:40–61` — Possible Duplicated Code.** `mm.Marshal(protov1.MessageV2(ee))` and `mm.Marshal(ee)` now use the same serializer, indentation and fallback. Normalize v1 input with `protoadapt.MessageV2Of` and share the formatting path.

- **`xds/internal/httpfilter/fault/fault_test.go:509–510,574–575` — Possible Duplicated Code.** Both tests repeat `lis := resources.Listeners[0].GetApiListener().GetApiListener()` followed by `err := lis.UnmarshalTo(hcm)`. A shared test helper could decode the listener and report errors in one place.

## Spec

The packet supplied the migration intent. The commit subjects also specify v1 support for `WithDetails` and a status compatibility test.

- **P1 · `encoding/proto/proto.go:27` — Legacy RPC messages fail in both directions.** Changing the import narrows both `proto.Message` assertions to types with `ProtoReflect`. The repository’s `SearchRequestV3` fails both `Marshal` and `Unmarshal` on the PR head. Handle v2 directly and adapt v1 with `protoadapt.MessageV2Of` before either operation.
  *Commit intent — “move from github.com/golang/protobuf to google.golang.org/protobuf/proto”*

- **P1 · `internal/status/status.go:163` — `Details()` returns a wrapper for v1 messages.** After `WithDetails` accepts a `*SearchRequestV3`, `any.UnmarshalNew()` returns `*impl.messageIfaceWrapper`. The assertions at `status/status_test.go:359` require both operands to implement v2, so they cannot cover this case. Return `protoadapt.MessageV1Of(detail)` and assert the original concrete type in a v1 round-trip test.
  *Commit intent — “WithDetails taking protoadapt.MessageV1” and “add compatibility test for status”*

- **P1 · `xds/internal/xdsclient/transport/loadreport.go:174–177` — An overflowing load-reporting interval can panic.** `CheckValid` checks protobuf’s wider range. An interval of −10 billion seconds previously failed conversion. `AsDuration()` now clamps it to the minimum Go duration, which reaches `time.NewTicker` at line 137 and panics. Reject intervals that cannot round-trip through `time.Duration` and require a positive interval before starting the ticker.
  *PR intent — “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”*

- **P2 · `balancer/rls/config.go:310` — RLS accepts timeouts outside Go’s range.** For a lookup timeout of 10 billion seconds, `ptypes.Duration` returned an error. `AsDuration()` silently caps it at about 292 years and `CheckValid()` succeeds. Reject conversions whose seconds or nanos change when converted back with `durationpb.New`.
  *PR intent — “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”*

- **P2 · `internal/binarylog/method_logger.go:31` — Binary logs lose legacy message payloads.** The assertions at lines 242 and 282 skip v1-only messages. Even with a compatible custom codec, `server.go:1471` passes the unary reply as an object. The logger recorded zero bytes for a three-byte legacy message. Adapt v1 messages before marshaling in both logging paths.
  *Commit intent — “move from github.com/golang/protobuf to google.golang.org/protobuf/proto”*

- **P2 · `encoding/proto/proto.go:27` — A typed nil request becomes an empty RPC.** A typed nil pointer passes the guard at `rpc_util.go:630`. The v2 marshaler returns empty bytes without an error where the old codec returned `ErrNil`, allowing a request to reach the server. Reject invalid reflected messages before marshaling and test typed nil separately from untyped nil.
  *Commit intent — “move from github.com/golang/protobuf to google.golang.org/protobuf/proto”*

- **P3 · `xds/internal/xdsclient/transport/loadreport.go:174–175` — Invalid intervals produce a misleading error.** The condition discards the validation error. The formatted `err` comes from a successful `Recv`, so the diagnostic reads `invalid load_reporting_interval: <nil>`. Use `if err := rInterval.CheckValid(); err != nil` and report that error.
  *PR intent — “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”*

- **P3 · `test/tools/go.mod:7` — The migration also downgrades `goimports`.** The unrelated `x/tools` downgrade changes the tool installed by `vet.sh:38`. Keep `v0.17.0` and its corresponding checksums while switching the protobuf generator.
  *PR intent — “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”*

### Verification

Temporary Go overlays reproduced the codec, status detail, binary logging and typed nil regressions on `review-head`. The same checks passed with the affected implementations from `main`. A separate check confirmed the RLS overflow. The existing codec, binary logging and focused status unit tests passed. The sandbox denied local TCP listeners for the broader status and xDS transport tests. The checkout remained unchanged.

**Standards — 6 findings.** Worst issue — the default codec breaks backward compatibility. **Spec — 8 findings.** Worst issue — legacy RPC messages fail to marshal and unmarshal.
