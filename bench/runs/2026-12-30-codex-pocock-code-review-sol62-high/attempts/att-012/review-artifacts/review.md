## Standards

### Documented standards

- **Commit history.** `CONTRIBUTING.md:57` calls for clean history and meaningful commit messages. The branch includes repeated merges and duplicate migration steps such as `69fd4119` / `406e5779` and `9c948d08` / `fa6e9304`. This makes the migration harder to review commit by commit. Consolidate the repeated commits before merging.

- **Single concern** — `test/tools/go.mod:7` downgrades `golang.org/x/tools` from `v0.17.0` to `v0.14.0`. `CONTRIBUTING.md:17` asks for PRs focused on a single concern. The downgrade also changes the pinned `goimports` version independently of the protobuf generator migration. Keep the existing pin unless the migration requires the downgrade.

- **Backward compatibility** — `internal/status/status.go:163` now appends `detail` directly. `Documentation/versioning.md` requires backward compatibility in minor releases. For a registered v1-only message, `UnmarshalNew` can return a v2 wrapper. Callers of the public `Status.Details()` can then fail a type assertion to the original Go type. The assertions in `status/status_test.go:359` require v2 support and miss this case. Append `protoadapt.MessageV1Of(detail)` and test a v1-only detail round trip.

### Baseline judgment calls

- **Possible Duplicated Code** — `internal/pretty/pretty.go:40–49` and `:50–61` both use `protojson.MarshalOptions`, `mm.Marshal(...)`, `fmt.Sprintf("%+v", ee)` on failure, and `return string(ret)`. Both branches now maintain the same formatting and fallback behavior. Normalize v1 inputs and share the marshal and fallback logic.

- **Possible Duplicated Code / Message Chains** — `xds/internal/httpfilter/fault/fault_test.go:509–510` and `:574–575` repeat `lis := resources.Listeners[0].GetApiListener().GetApiListener()` and `err := lis.UnmarshalTo(hcm)`. Both tests depend on the same listener structure and decoding steps. Extract a test helper that returns the decoded HTTP connection manager.

- **Possible Duplicated Code** — `internal/testutils/xds/e2e/clientresources.go:131` and `status/status_test.go:445` both use `anypb.New(...)` followed by `panic(fmt.Sprintf("anypb.New(%+v) failed: %v", ...))`. The two helpers maintain the same failure handling. Share a `testutils.MustMarshalAny` helper.

## Spec

All three findings concern the packet’s stated intent. “The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository.”

- **Incorrect error reporting** — `xds/internal/xdsclient/transport/loadreport.go:174` discards the `CheckValid` error and formats the successful `Recv` call’s `err`. Invalid intervals now report `invalid load_reporting_interval: <nil>`. Use `if err := rInterval.CheckValid(); err != nil {` to capture the validation error.

- **Legacy status details lose their original Go type** — `internal/status/status.go:163` returns the v2 wrapper from `UnmarshalNew()` directly. Callers passing a registered v1-only message to `WithDetails` can no longer type-assert the result to the original message type. Convert it back with `protoadapt.MessageV1Of(detail)`.

- **Partial migration** — `channelz/service/func_linux.go:32` and `channelz/service/service.go:85` still call `ptypes.DurationProto` and `ptypes.TimestampProto`. `xds/internal/xdsclient/bootstrap/bootstrap.go:473` still uses `jsonpb.Unmarshaler`. These production paths retain legacy imports despite available v2 equivalents.

The focused status detail and RLS configuration tests passed. The sandbox blocked loopback listeners for `Test/StatusDetails` and `Test/ReportLoad`, leaving those integration checks unverified.

**Standards — 6 findings.** The most serious is the public status detail type regression. **Spec — 3 findings.** The most serious is the loss of the original Go type for legacy details.
