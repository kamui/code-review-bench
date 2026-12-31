# Code review: grpc/grpc-go#6919 (`main...review-head`)

Fixed point `main` (5051eeae), head b8374114, 37 commits, 68 files. No originating issue text was available, so the Spec axis used the packet's stated intent: "The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository." The full test suite and `vet.sh` were not run.

## Standards

Most of the diff is a clean import swap. The main problems are backward-compatibility breaks and a dependency downgrade.

To check compatibility, the same probe program was run against `main` and `review-head`, using an APIv1-only message (one with `Reset/String/ProtoMessage` but no `ProtoReflect`):

| Call | main | review-head |
|---|---|---|
| `GetCodec("proto").Marshal(legacy)` | `0a0178`, nil error | `failed to marshal, message is *main.Legacy, want proto.Message` |
| `GetCodec("proto").Unmarshal(…, legacy)` | nil error | `failed to unmarshal, message is *main.Legacy, want proto.Message` |
| `status.WithDetails(legacy)` then `Details()[0]` | `*main.Legacy` | `*impl.messageIfaceWrapper`, so a `.(*Legacy)` assertion fails |

### Hard violations (documented standard)

#### S1. Default codec no longer accepts APIv1 messages

- **Where:** `encoding/proto/proto.go:41` and `:49`
- **Standard:** `Documentation/versioning.md`: "MINOR releases will not break backward compatibility", except for experimental, deprecated or inherently flawed APIs. None of those apply.
- **Claim:** `v.(proto.Message)` used to match the APIv1 interface. It now matches only APIv2, which requires `ProtoReflect`.
- **Why it matters:** This is the default codec for every RPC. Users whose messages come from old `protoc-gen-go` or similar generators will have every RPC fail at runtime, with no compile error.
- **Fix:** Accept both versions through a small helper used by `Marshal` and `Unmarshal`. It should switch on `protoadapt.MessageV1` (convert with `protoadapt.MessageV2Of`) and `protoadapt.MessageV2`. Add a legacy-message test.

#### S2. `Status.Details()` returns an internal wrapper for APIv1 messages

- **Where:** `internal/status/status.go:158-163`
- **Standard:** `Documentation/versioning.md`, same rule as S1. This is public API through `status.Status`.
- **Claim:** The old code returned `detail.Message`, the user's concrete type. The new code appends the raw `UnmarshalNew()` result, which for legacy types is a protobuf-internal wrapper.
- **Why it matters:** The usual `switch d := detail.(type) { case *mypb.Foo: }` pattern silently stops matching. `WithDetails` still accepts these messages, so the round trip is now asymmetric.
- **Fix:** `details = append(details, protoadapt.MessageV1Of(detail))`, plus a round-trip test with an APIv1-only message. (Commit 54e1afbe added a status compatibility test, but c784e0a7 deleted it.)

#### S3. Unrelated dependency downgrade in the tools module

- **Where:** `test/tools/go.mod:7` and `:16`, plus `test/tools/go.sum`
- **Standard:** `CONTRIBUTING.md`: PRs should be "narrowly focused on addressing a single concern", and "Keep your PR up to date with upstream/master".
- **Claim:** `golang.org/x/tools` goes from v0.17.0 to v0.14.0, and `golang.org/x/sys v0.13.0` comes back as an indirect dependency. The base commit 5051eeae (#6939) had just raised `x/tools` from v0.15.0 to v0.17.0. This looks like a bad conflict resolution.
- **Why it matters:** It undoes part of the previous PR and pins an older `goimports` for `vet.sh`.
- **Fix:** Start from main's `go.mod` and `go.sum`, swap only `github.com/golang/protobuf` for `google.golang.org/protobuf v1.32.0`, then tidy.

#### S4. Commit history (minor)

- **Where:** branch history
- **Standard:** `CONTRIBUTING.md`: "Maintain clean commit history and use meaningful commit messages".
- **Claim:** There are 37 commits, including merges, duplicated commits (for example "durationpb.New", "refactor durationToSecUsec" and "tidy" each appear more than once) and "resolve conflicts and add changes".
- **Fix:** Squash. This doesn't matter if maintainers squash on merge.

### Judgement calls

#### S5. Validation error is discarded and a nil error is printed (definite bug, but no repo document covers it)

- **Where:** `xds/internal/xdsclient/transport/loadreport.go:174-175`
  ```go
  if rInterval.CheckValid() != nil {
      return nil, 0, fmt.Errorf("invalid load_reporting_interval: %v", err)
  }
  ```
- **Claim:** `err` is the already-checked, nil error from `stream.Recv()`, so the message always reads `invalid load_reporting_interval: <nil>`.
- **Fix:** `if err := rInterval.CheckValid(); err != nil { … }`.

#### S6. Binary logging drops APIv1 message payloads

- **Where:** `internal/binarylog/method_logger.go:242` and `:282`
- **Claim:** This is the same type-assertion narrowing as S1. Legacy messages now fall through to "message to log is neither proto.message nor []byte" and are logged with empty data. This was found by reading the code, not by running it. It is hidden while S1 blocks these messages, and becomes visible once that is fixed or a custom codec is used.
- **Smell:** possible **Duplicated Code**. The same assertion cascade appears in the client and server variants, and in the codec.
- **Fix:** Handle `protoadapt.MessageV1` in both places, ideally with one shared helper.

#### S7. Possible Duplicated Code in `ToJSON`

- **Where:** `internal/pretty/pretty.go:39-62`
- **Claim:** After the change, the `protov1.Message` and `protov2.Message` cases do the same thing: `protojson` marshal, same fallback, same comment. The file also still imports the deprecated `github.com/golang/protobuf/proto`, for the case type and `protov1.MessageV2(ee)`, although this PR uses `protoadapt` elsewhere.
- **Fix:** Convert V1 with `protoadapt.MessageV2Of`, share one marshal path, and drop the old import.

#### S8. Test uses a package reserved for generated code

- **Where:** `status/status_test.go:34` and `:412`, `protoimpl.X.NewError("invalid empty type URL")`
- **Claim:** The `protoimpl` package doc says it "should only ever be imported by generated messages". The test also pins the protobuf library's exact error text, including its `proto:` prefix.
- **Why it matters:** A protobuf upgrade could break the test for unrelated reasons.
- **Fix:** Take the expected error from the public API, e.g. `_, err := (&anypb.Any{}).UnmarshalNew()`, or only assert that the entry is an `error`.

#### S9. Two names for one type

- **Where:** `status/status_test.go:33` and `:359`
- **Claim:** `protoreflect.ProtoMessage` is the same type as `proto.Message`, which this file already imports and uses.
- **Fix:** Use `proto.Message` and drop the `protoreflect` import.

#### S10. Over-long durations are now clamped instead of rejected

- **Where:** `balancer/rls/config.go:310` and `xds/internal/xdsclient/transport/loadreport.go:174-177`
- **Claim:** `ptypes.Duration` returned an error when a valid proto duration overflowed `time.Duration` (about 292 years). `CheckValid` passes these, and `AsDuration` saturates.
- **Why it matters:** Practical impact is very low, but config that used to be rejected is now accepted.
- **Fix:** Accept it and mention it in the PR description.

#### S11. Import grouping (nit)

- **Where:** `test/end2end_test.go:78-79` and `xds/internal/xdsclient/loadreport_test.go:37`
- **Claim:** Un-renamed `google.golang.org/protobuf/...` imports sit in the renamed `*pb` group. Most other files in this diff put them in the main third-party group. This is convention only; no document states it.
- **Fix:** Move them up.

### Checked, no finding

- **`WithDetails` signature:** `protoadapt.MessageV1` is an alias of the same underlying interface as the old `proto.Message`, so existing callers still compile.
- **`vet.sh` text rules:** no breach of the import-rename, copyright or test-naming rules seen in the diff.
- **New dependencies:** none. `google.golang.org/protobuf` was already in use.
- **Other smells:** the number of files touched is inherent to an import migration, so Shotgun Surgery was not flagged.

## Spec

The mechanical migration is broadly right, but it does not preserve behaviour in three places that matter: the default codec, `Status.Details()`, and typed-nil handling. It also leaves some old-module uses behind and downgrades one unrelated dependency.

The "before" and "after" results below come from running the same probe tests with `go test -overlay`, once on review-head and once with the merge-base versions of the six relevant production files. `go vet ./...` on the root module is clean, and `go build ./...` in `examples` succeeds. Existing tests pass for `status`, `encoding`, `internal/binarylog`, `balancer/rls`, and the `xds` packages `xdsresource`, `transport`, `httpfilter` and `clusterspecifier`. None of them cover the regressions below.

### (c) Implemented, but wrong

#### C1. High: the default codec rejects v1-only messages

- **Where:** `encoding/proto/proto.go:41` and `:49`
- **Spec:** "migrates protobuf imports and call sites to google.golang.org/protobuf"
- **Claim:** `v.(proto.Message)` used to assert the v1 interface (`Reset/String/ProtoMessage`). It now asserts the v2 interface, which requires `ProtoReflect()`. Messages without `ProtoReflect()`, such as output from old `protoc-gen-go` or hand-written v1 types, no longer satisfy it.
- **Evidence:** A unary RPC using the repo's own v1-only type, `reflection/grpc_testing_not_regenerate.SearchRequestV3`, succeeded before. It now fails with `code = Internal desc = grpc: error while marshaling: failed to marshal, message is *grpc_testing_not_regenerate.SearchRequestV3, want proto.Message`. `Unmarshal` fails the same way.
- **Why it matters:** This is the default codec. Any user with old generated stubs has every RPC fail at runtime after upgrading, with no compile error.
- **Fix:** Accept both interfaces in `Marshal` and `Unmarshal`: use `proto.Message` directly, and convert `protoadapt.MessageV1` with `protoadapt.MessageV2Of`. Add a v1-only test.

#### C2. High: `Status.Details()` returns an internal wrapper for v1-only detail types

- **Where:** `internal/status/status.go:158-163`
- **Spec:** "migrates protobuf imports and call sites to google.golang.org/protobuf"
- **Claim:** The old `ptypes.DynamicAny` path unwrapped the result with `proto.MessageV1(...)`. `any.UnmarshalNew()` does not.
- **Evidence:** For `WithDetails(&SearchRequestV3{…})` followed by `Details()[0]`, the result was `*grpc_testing_not_regenerate.SearchRequestV3` before and is `*impl.messageIfaceWrapper` now. The wrapper fails assertions to both the concrete type and the v1 `Message` interface.
- **Why it matters:** `switch d := d.(type) { case *mypb.MyDetail: … }` silently stops matching, so error-handling logic is skipped. `WithDetails` still accepts these types, so the API no longer round-trips.
- **Fix:** `details = append(details, protoadapt.MessageV1Of(detail))`. This returns ordinary generated messages unchanged and unwraps legacy ones. Add a v1-only round-trip test.

#### C3. Medium: typed-nil messages now encode as valid empty messages

- **Where:** `encoding/proto/proto.go:45` and `internal/status/status.go:141`
- **Spec:** "migrates protobuf imports and call sites to google.golang.org/protobuf"
- **Claim:** The old `proto.Marshal` returned `ErrNil` for a typed-nil pointer. The v2 `proto.Marshal` and `anypb.New` return empty bytes and no error.
- **Evidence:**

  | Case | Before | After |
  |---|---|---|
  | Unary handler returns `(*SimpleResponse)(nil), nil` | client gets `Internal … proto: Marshal called with nil` | client gets OK with an empty response |
  | `WithDetails((*SimpleResponse)(nil))` | returns an error | succeeds and appends an empty detail |

- **Why it matters:** A handler that mistakenly returns `nil, nil` used to fail loudly. It now looks like a successful empty reply. An untyped nil passed to `WithDetails` still errors.
- **Fix:** Reject invalid messages explicitly (`!m.ProtoReflect().IsValid()`). If the new behaviour is intended, document it in the release notes and pin it with a test.

#### C4. Medium: LRS validation error is discarded

- **Where:** `xds/internal/xdsclient/transport/loadreport.go:174-175`
- **Spec:** "migrates protobuf imports and call sites to google.golang.org/protobuf"
- **Claim:** `if rInterval.CheckValid() != nil { … fmt.Errorf("…: %v", err) }` formats the outer `err` from `stream.Recv()`, which is always nil at that point.
- **Evidence:** With a nil interval, the message was `invalid load_reporting_interval: duration: nil Duration` before, and `{Seconds:1, Nanos:-1}` gave the equivalent sign-mismatch text. Both now give `invalid load_reporting_interval: <nil>`.
- **Why it matters:** An operator debugging a misbehaving LRS server gets a warning that hides the cause. The function does still return an error.
- **Fix:** `if err := rInterval.CheckValid(); err != nil { … }`.

#### C5. Medium: binary logging drops v1-only message payloads

- **Where:** `internal/binarylog/method_logger.go:242` and `:282`
- **Spec:** "migrates protobuf imports and call sites to google.golang.org/protobuf"
- **Claim:** This has the same cause as C1, but it needs its own fix.
- **Evidence:** Logging a v1-only `ClientMessage` recorded length 3 before and records length 0 now.
- **Why it matters:** With a custom codec that handles v1 messages, the RPC works but the log entry has no payload. The only sign is an info log saying "neither proto.message nor []byte". Fixing only the codec would leave this in place for all v1-only users.
- **Fix:** Add a `protoadapt.MessageV1` branch in both `toProto` methods.

#### C6. Low: durations over about 292 years saturate instead of erroring

- **Where:** `balancer/rls/config.go:310` and `xds/internal/xdsclient/transport/loadreport.go:174-177`
- **Spec:** "migrates protobuf imports and call sites to google.golang.org/protobuf"
- **Claim:** `ptypes.Duration` rejected values that overflow `time.Duration`. `CheckValid` allows up to ±10,000 years, and `AsDuration` clamps.
- **Evidence:** 9460800000s was `out of range for time.Duration` before. It is now `2562047h47m16.85s` with no error, in both places.
- **Why it matters:** An out-of-range RLS config or LRS interval is accepted rather than rejected. Practical impact is minimal, and RLS caps `max_age` at 5 minutes anyway.
- **Fix:** Accept and note it, or add an overflow check.

### (a) Missing or partial

#### A1. Medium: old-module imports remain in non-generated code

- **Where:** `channelz/service/service.go:26` and the other files listed here

  | Location | Remaining use | Necessary? |
  |---|---|---|
  | `channelz/service/service.go:26-27` | `ptypes`, `wrappers` | No: `timestamppb.New` + `CheckValid`, `wrapperspb` |
  | `channelz/service/func_linux.go:24-25` | `ptypes`, `duration` | No: `durationpb.New` |
  | `channelz/service/service_test.go:30-31`, `channelz/service/service_sktopt_test.go:34,40` | `proto`, `ptypes`, `duration` | No |
  | `credentials/credentials.go:31` (used at `:290`) | exported `OtherChannelzSecurityValue.Value proto.Message` | No: `protoadapt.MessageV1` is the same type alias, so the API is unchanged |
  | `xds/internal/xdsclient/bootstrap/bootstrap.go:32` (used at `:473`) | `jsonpb.Unmarshaler{AllowUnknownFields: true}` | No: `protojson.UnmarshalOptions{DiscardUnknown: true}`, after checking parsing differences |
  | `internal/pretty/pretty.go:27` | `protov1.Message`, `protov1.MessageV2` | No: `protoadapt.MessageV1` / `MessageV2Of` |
  | `reflection/grpc_testing_not_regenerate/testv3.go:41` | generated v1 fixture | **Yes**, deliberately kept as old output |

- **Spec:** "across the repository"
- **Why it matters:** The deprecated module remains a direct dependency at `go.mod:11`, and the production packages above still import it. Two commits say "revert changes in channelz", so that omission looks deliberate, but the stated intent does not mention it.
- **Fix:** Finish these files, or narrow the PR description and track the rest as follow-up.

### (b) Not asked for

#### B1. Medium: `golang.org/x/tools` downgraded from v0.17.0 to v0.14.0

- **Where:** `test/tools/go.mod:7`, `:16`, and the matching `test/tools/go.sum` lines
- **Spec:** "migrates protobuf imports and call sites". This is neither.
- **Claim:** The base commit 5051eeae ("Update go mod (#6939)") has v0.17.0. The branch had v0.14.0 before the final merge, and b8374114 kept the branch's value. This looks like a conflict-resolution mistake. It also moves `x/sync` from v0.6.0 to v0.4.0 in `go.sum` and adds an indirect `x/sys v0.13.0`.
- **Why it matters:** It silently reverts part of a just-merged dependency update and pins an older `goimports` for `vet.sh`.
- **Fix:** Restore v0.17.0, keep only the `protoc-gen-go` module swap, and re-run `go mod tidy`. Tidy could not be run offline for this review.

### Checked, no finding

- **`protoc-gen-go` swap:** the change in `test/tools/tools.go` is in scope and matches the path `regenerate.sh:35` already installs.
- **Nested `go.mod` files:** their `// indirect` entries follow from the root module's requirement. The direct requirement in the root `go.mod` stays necessary while the imports in A1 and the fixture exist.
- **Exported signature:** `WithDetails(...protoadapt.MessageV1)` is identical to the old one, because both names alias `protoiface.MessageV1`.
- **`Any` handling:** `ptypes.Is`/`UnmarshalAny` to `MessageIs`/`UnmarshalTo` is equivalent, including for a nil `Any`.
- **Constructors:** `durationpb.New` and `timestamppb.Now` are equivalent to the old calls.
- **`pretty.ToJSON`:** output matched for the v2 and v1-only messages tried. A typed nil now prints `{}` instead of `<nil>`, which affects debug output only.
- **`Details()` error text:** for an empty type URL it changed from `message type url "" is invalid` to `invalid empty type URL`. The test was updated to match.

## Summary

**Standards:** 11 findings (4 hard violations, 7 judgement calls); the worst is S1, the default codec rejecting APIv1 messages against the documented compatibility policy. **Spec:** 8 findings (6 implemented but wrong, 1 partial, 1 not asked for); the worst is C1, where RPCs using v1-only messages now fail at runtime.
