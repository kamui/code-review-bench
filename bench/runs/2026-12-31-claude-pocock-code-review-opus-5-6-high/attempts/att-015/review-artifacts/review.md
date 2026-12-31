# Code review: grpc/grpc-go#6919 (`main...review-head`)

- **Fixed point:** `main` (5051eeae), reviewed at `review-head` (b8374114): 37 commits, 68 files.
- **Spec used:** the packet's one-line intent statement, "The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository." No issue text or design document was available.
- **Overlap:** the two axes were reviewed independently and are not merged, so some defects appear under both headings.

## Standards

Sources: `CONTRIBUTING.md`, `vet.sh`, `Documentation/{anti-patterns,encoding,rpc-errors,versioning}.md`, plus the smell baseline. This reader ran no tests.

### Hard violations

#### S1. `encoding/proto/proto.go:26` (effect at 41 and 49): the default codec stops accepting v1-only messages

**Hard violation** of `Documentation/versioning.md`: "MINOR releases will not break backward compatibility", except for experimental, deprecated or inherently flawed APIs. None of those apply to the default `proto` codec.

```go
-	"github.com/golang/protobuf/proto"
 	"google.golang.org/grpc/encoding"
+	"google.golang.org/protobuf/proto"
```

**Why it matters:** the unchanged line `vv, ok := v.(proto.Message)` now means something different. It used to match any type with `Reset`/`String`/`ProtoMessage`; it now requires `ProtoReflect()`. Messages from older `protoc-gen-go`, or from generators that don't emit `ProtoReflect`, worked before. RPCs using them now fail at runtime with `failed to marshal, message is %T, want proto.Message`, with no compile error. The PR handles this case in `WithDetails` through `protoadapt`, but not here.

**Suggested fix:** in both `Marshal` and `Unmarshal`, accept `protoadapt.MessageV2` as is and convert `protoadapt.MessageV1` with `protoadapt.MessageV2Of`. Add a test with a v1-only message.

#### S2. `internal/status/status.go:158-163`: `Details()` returns a different dynamic type for v1-only messages

**Hard violation** of the same `Documentation/versioning.md` rule. `Documentation/rpc-errors.md` also documents `status.Details` as how clients read error details.

```go
-		detail := &ptypes.DynamicAny{}
-		if err := ptypes.UnmarshalAny(any, detail); err != nil {
+		detail, err := any.UnmarshalNew()
...
-		details = append(details, detail.Message)
+		details = append(details, detail)
```

**Why it matters:** the old path unwrapped the result to the user's concrete type through `proto.MessageV1(...)`. `UnmarshalNew` returns protobuf's unexported `*impl.messageIfaceWrapper` for a legacy type, so a caller's `case *mypb.LegacyDetail:` silently stops matching. `WithDetails` still accepts `MessageV1`, so the round trip is now asymmetric. Messages that implement `ProtoReflect` are unaffected.

**Suggested fix:** `details = append(details, protoadapt.MessageV1Of(detail))`, plus a round-trip test with a v1-only message.

#### S3. `test/tools/go.mod:7,16` (and `go.sum`): unrelated downgrade of `golang.org/x/tools`

**Hard violation** of `CONTRIBUTING.md`: "small PRs that are narrowly focused on addressing a single concern", and "Keep your PR up to date with upstream/master".

```
-	golang.org/x/tools v0.17.0
+	golang.org/x/tools v0.14.0
...
+	golang.org/x/sys v0.13.0 // indirect
```

**Why it matters:** `main`'s tip commit, 5051eeae "Update go mod (#6939)", has just set v0.17.0. The last commit here is a merge titled "resolve conflicts and add changes", so this looks like a bad conflict resolution. `vet.sh -install` builds `goimports` from this module, so the lint tool is rolled back too. The `golang/protobuf` to `google.golang.org/protobuf` swap in the same file is in scope and correct.

**Suggested fix:** take `main`'s `test/tools/go.mod` and `go.sum`, reapply only the protobuf change, then run `go mod tidy`.

#### S4. Commit history (37 commits)

**Hard violation** of `CONTRIBUTING.md`: "Maintain clean commit history and use meaningful commit messages. PRs with messy commit history are difficult to review and won't be merged."

**Evidence:** the same series appears twice (`da3facf0`/`47c76efe`, `406e5779`/`69fd4119`, `ebdb1c43`/`83b6619e`). Seven of the 37 commits are merges. Subjects include `tidy` (three times), `nix newlines`, `rm whitespace` and `resolve conflicts and add changes`.

**Why it matters:** the last of those subjects hides the downgrade in S3. The impact is low if maintainers squash on merge.

**Suggested fix:** squash or curate before merging. The same document says not to rebase mid-review, so do it at the end.

### Judgement calls

#### S5. `internal/pretty/pretty.go:39-62`: possible Duplicated Code

**Judgement call.**

```go
case protov1.Message:
	mm := protojson.MarshalOptions{Indent: jsonIndent}
	ret, err := mm.Marshal(protov1.MessageV2(ee))
```

**Why it matters:** both proto branches now do the same thing, including the same comment and fallback. `Multiline: true` in the second branch is implied by a non-empty `Indent`. The file also keeps a `golang/protobuf` import only for this conversion, while `status.go` in the same PR uses `protoadapt`.

**Suggested fix:** normalise with `protoadapt.MessageV2Of` and share one marshal path. That also removes the old import, which is the PR's goal.

#### S6. `status/status_test.go:34,412`: test imports `runtime/protoimpl`

**Judgement call** (no baseline smell or repo rule).

```go
protoimpl.X.NewError("invalid empty type URL"),
```

**Why it matters:** that package's doc says "WARNING: This package should only ever be imported by generated messages." This is the only non-generated file in the repo that imports it. It also ties the test to protobuf's internal error text.

**Suggested fix:** get the expected error from the public API, for example `_, wantErr := (&anypb.Any{}).UnmarshalNew()`, or only check that the first element is an `error`.

#### S7. `status/status_test.go:359`: two names for one type

**Judgement call** (naming consistency).

```go
proto.Equal(details[i].(protoreflect.ProtoMessage), tc.details[i].(protoreflect.ProtoMessage))
```

**Why it matters:** `protoreflect.ProtoMessage` is the same type as `proto.Message`, which the file already imports and uses. The extra import exists only for this line.

**Suggested fix:** use `proto.Message` and drop the `protoreflect` import.

#### S8. `xds/internal/httpfilter/fault/fault_test.go:509-510` and `574-575`: possible Mysterious Name

**Judgement call.**

```go
lis := resources.Listeners[0].GetApiListener().GetApiListener()
err := lis.UnmarshalTo(hcm)
```

**Why it matters:** `lis` normally means a `net.Listener` or a Listener resource in this repo. Here it is an `*anypb.Any` wrapping an `HttpConnectionManager`.

**Suggested fix:** rename it to something like `apiLis`, or inline it as `if err := ….UnmarshalTo(hcm); err != nil`.

### Noted by this reader, outside the documented standards

#### S9. `xds/internal/xdsclient/transport/loadreport.go:173-176`: the real error is discarded

**Correctness bug**; no documented standard covers it.

```go
rInterval := resp.GetLoadReportingInterval()
if rInterval.CheckValid() != nil {
	return nil, 0, fmt.Errorf("invalid load_reporting_interval: %v", err)
}
```

**Why it matters:** `err` here is the one from `stream.Recv()`, already known to be nil. The message always reads `invalid load_reporting_interval: <nil>`. On `main` it carried the cause.

**Suggested fix:** `if err := rInterval.CheckValid(); err != nil {`.

### Checked and found clean

- `WithDetails` stays source-compatible: `protoadapt.MessageV1` and the old `proto.Message` alias the same type.
- The diff adds no files and no new dependency to the grpc module.
- The `vet.sh` protobuf exclusions are still needed by the files that keep the old imports.
- `gofmt -s -l` is clean on all changed Go files, and `go vet` is clean on the seven packages this reader ran.

## Spec

Two readings of the spec are used below:

- **Literal:** "The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository."
- **Implied, not literal text:** a migration preserves existing behaviour and public API compatibility unless stated otherwise.

"Old" and "new" are outputs this reader observed by running the same probe tests against `main` and head, unless noted.

### (a) Missing or partial

#### P1. Several non-generated files still use `github.com/golang/protobuf`

**Medium/low.** Spec: "…across the repository."

Where it remains:

- `channelz/service/service.go:26-27`: `ptypes`, `ptypes/wrappers`
- `channelz/service/func_linux.go:24-25`: `ptypes`, `ptypes/duration`
- `channelz/service/service_test.go:30-31` and `channelz/service/service_sktopt_test.go:34,40`
- `credentials/credentials.go:31`: `proto.Message`, used in the public `OtherChannelzSecurityValue.Value`
- `xds/internal/xdsclient/bootstrap/bootstrap.go:32,473`: `jsonpb.Unmarshaler`
- `internal/pretty/pretty.go:27`: `protov1`, although `protoadapt` offers the same type and conversion

`reflection/grpc_testing_not_regenerate/testv3.go` is intentionally frozen and not counted.

**Why it matters:** `github.com/golang/protobuf` stays a direct dependency (`go.mod:11`), and `vet.sh:97,153` still needs its rules for it. The omissions look deliberate ("revert changes in channelz", "get up to date bootstrap.go"), but the PR statement mentions no exclusion.

**Suggested fix:** narrow the PR description, or finish the migration: `timestamppb`, `durationpb` and `wrapperspb` in channelz; `protoadapt.MessageV1` in credentials and pretty (an alias of the same interface, so API-compatible); `protojson.UnmarshalOptions{DiscardUnknown: true}` in bootstrap.

### (b) Not asked for

#### P2. `test/tools/go.mod:7,16` downgrades `golang.org/x/tools` from v0.17.0 to v0.14.0

**Low/medium.** Spec: "migrates protobuf imports and call sites", so protobuf only.

**What is wrong:** `main`'s tip commit 5051eeae ("Update go mod (#6939)") had just raised `x/tools` to v0.17.0. This branch reverts that, brings back `x/sys v0.13.0`, and lowers `x/sync` from v0.6.0 to v0.4.0 in `go.sum`. It looks like a bad conflict resolution in b8374114; that is inferred from the commit message.

**Why it matters:** `vet.sh` installs `goimports` and `staticcheck` from this module, so CI tooling silently regresses. `go mod tidy` could not be run offline.

**Suggested fix:** restore `x/tools v0.17.0` and re-tidy. Keep only the switch to `google.golang.org/protobuf/cmd/protoc-gen-go`, which is in scope and matches `regenerate.sh:35`.

### (c) Looks implemented, but wrong

#### P3. `encoding/proto/proto.go:41,49`: the default codec rejects messages that only implement the old API

**High.** Spec: implied compatibility.

**What is wrong:** `v.(proto.Message)` used to match any type with `Reset`, `String` and `ProtoMessage`. It now also requires `ProtoReflect()`, which code from older `protoc-gen-go` or gogo/protobuf lacks. Observed with a v1-only struct:

- Old: `Marshal` returns `"\n\x01a"`; `Unmarshal` succeeds.
- New: `failed to marshal, message is *test.legacyMsg, want proto.Message`, and the same kind of error for `Unmarshal`.

**Same cause, second place:** `internal/binarylog/method_logger.go:242,282`. A v1-only message is now logged with an empty payload, where the old code recorded `length:3 data:"\n\x01a"`. This affects users of custom codecs too.

**Why it matters:** this is gRPC's default codec, so every RPC using such types fails at runtime with no compile error. Existing tests don't cover it and pass.

**Suggested fix:** add a helper that switches on `proto.Message`, then on `protoadapt.MessageV1` converted with `protoadapt.MessageV2Of(v)`. Use it in both files and add a v1-only codec test.

#### P4. `internal/status/status.go:158-163`: `Status.Details()` returns an internal wrapper for old-API messages

**High/medium.** Spec: implied compatibility.

**What is wrong:** the old `ptypes.DynamicAny` path unwrapped the result through `proto.MessageV1(...)`. `UnmarshalNew()` returns the v2 wrapper and the code appends it as is. Observed with a registered v1-only message added through `WithDetails`:

- Old: `Details()[0]` is `*test.legacyMsg`.
- New: `*impl.messageIfaceWrapper`, which satisfies neither `.(*legacyMsg)` nor the v1 `proto.Message` interface.

**Why it matters:** `WithDetails` still accepts `MessageV1`, so the round trip is broken. Callers' type switches on details silently stop matching.

**Suggested fix:** `details = append(details, protoadapt.MessageV1Of(detail))`. Messages that implement both APIs keep their concrete type. Add a round-trip test.

#### P5. `encoding/proto/proto.go:45` and `internal/status/status.go:141`: typed-nil messages now succeed instead of returning an error

**Medium.** Spec: implied behaviour preservation.

**What is wrong:** v1 `proto.Marshal` returns `ErrNil` for a typed nil pointer. v2 returns empty bytes and no error. Observed:

| Case | Old | New |
|---|---|---|
| Unary handler does `return nil, nil` | client gets `code = Internal … proto: Marshal called with nil` | client gets OK and an empty reply |
| Client passes a nil `*Empty` request | `Internal` error | RPC is sent and succeeds |
| `WithDetails((*testpb.Empty)(nil))` | returns an error | succeeds and attaches an empty detail |

**Why it matters:** a common handler bug that used to fail loudly now looks like a valid default response.

**Suggested fix:** if this is acceptable, state it in the PR or release notes. Otherwise, check `!m.ProtoReflect().IsValid()` before marshalling and return an error.

#### P6. `xds/internal/xdsclient/transport/loadreport.go:174-175`: the LRS interval error always prints `<nil>`

**Medium/low, clear bug.** Spec: implied behaviour preservation.

**What is wrong:** `if rInterval.CheckValid() != nil { … fmt.Errorf("…: %v", err) }` discards the validation error and formats the outer `err`, which is always nil there. Observed for a missing interval, and for `{seconds:1 nanos:-1}`:

- Old: `invalid load_reporting_interval: duration: nil Duration` (or `…different signs`).
- New: `invalid load_reporting_interval: <nil>`.

**Why it matters:** control flow is still right, but the "Reading from LRS stream failed" warning loses its cause.

**Suggested fix:** `if err := rInterval.CheckValid(); err != nil { … }`.

#### P7. `balancer/rls/config.go:310` and `xds/internal/xdsclient/transport/loadreport.go:174-177`: durations beyond about 292 years are clamped instead of rejected

**Low.** Spec: implied behaviour preservation.

**What is wrong:** `ptypes.Duration` returned an error on `time.Duration` overflow. `CheckValid` only enforces ±10,000 years, and `AsDuration` saturates. Observed with `9467280000s` (about 300 years):

- RLS `ParseConfig` with that `maxAge` or `lookupServiceTimeout`: old "out of range for time.Duration", new accepted.
- LRS interval: old error, new `2562047h47m16.85s`. At −300 years, the new value is `MinInt64`.

**Why it matters:** from reading the code, a non-positive interval reaches `time.NewTicker` at `loadreport.go:137`, which panics. An interval of `-1s` already got through on `main`, so only the overflow range is new.

**Suggested fix:** accept and document the clamping, or add an explicit range check. Rejecting `interval <= 0` for LRS would also close the older gap.

### Checked and found correct

- `UnmarshalTo` and `MessageIs` in rls, fault, rbac, router, filter_chain and unmarshal_lds match the old handling of nil, wrong-type and URL-suffix inputs; only error wording differs.
- `durationpb.New`, `timestamppb.Now` and the well-known-type import swaps are equivalent to what they replace.
- `internal/pretty` still renders v1-only messages as JSON, with small differences in log text.

### Tests run

- `go build ./...` and `go vet ./...` were clean in the root module. `go vet ./...` was clean in `examples` and `cmd/protoc-gen-go-grpc`.
- Focused package tests all passed: root, `status`, `stats`, `orca`, `reflection`, `encoding/...`, `binarylog`, `channelz/service`, `credentials/alts`, `balancer/{rls,grpclb}`, `internal/{binarylog,testutils,transport,xds/rbac}`, `xds/csds`, `xds/internal/resolver` and `xds/internal/{clusterspecifier,httpfilter,xdsclient}/...`.
- Not run: the existing `./test`, `./test/xds` and `./interop` suites. The other nested modules could not be checked because their dependencies are not cached.

## Summary

Standards: 9 findings (4 hard violations, 4 judgement calls, 1 correctness bug outside the standards), worst is S1, the default codec no longer accepting v1-only messages. Spec: 7 findings (1 missing, 1 unrequested, 5 wrong), worst is P3, the same codec break confirmed by a probe test.
