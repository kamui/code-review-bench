## Standards

The most serious problems are two backward-compatibility regressions and a broken error message.

### Hard violations (documented standards)

**1. The default codec now rejects v1-only protobuf messages** (`encoding/proto/proto.go:40-53`)
- **Standard:** `Documentation/versioning.md`: "MINOR releases will not break backward compatibility". None of the listed exceptions applies.
- **Why it matters:** swapping the import changes what `v.(proto.Message)` means. A message with only `Reset`/`String`/`ProtoMessage` (old generated code or gogo-style) can no longer be sent or received.
- **Verified:** with a scratch overlay test, head returns `failed to marshal, message is *status_test.zzLegacy, want proto.Message`. With `main`'s `proto.go` and `status.go` overlaid, it marshals to `[10 1 120]`. `Unmarshal` has the same assertion (read, not run).
- **Fix:** accept both types, converting `protoadapt.MessageV1` with `protoadapt.MessageV2Of`.
- **Same pattern in binary logging:** `internal/binarylog/method_logger.go:242` and `:282` would now drop v1 message payloads and only log an info line (found by reading the code).

**2. `Status.Details()` returns a different type for v1 messages** (`internal/status/status.go:158-163`)
- **Standard:** the same versioning rule.
- **Why it matters:** callers doing `d.(*pkg.Type)` on a legacy detail will now fail the assertion.
- **Verified:** same overlay test. Head returns `*impl.messageIfaceWrapper`; with the `main` files it returns `*status_test.zzLegacy`.
- **Fix:** unwrap to the original type after `UnmarshalNew()`, for example with `protoadapt.MessageV1Of` for wrapped legacy messages. Keep v2 messages as they are.
- **Not a break:** the `WithDetails` signature is fine, because `protoadapt.MessageV1` is the same type as the old `proto.Message`.

**3. Unrelated tool downgrade** (`test/tools/go.mod`)
- **Standard:** `CONTRIBUTING.md`: PRs should be "narrowly focused on addressing a single concern".
- **Why it matters:** `golang.org/x/tools` goes from v0.17.0 to v0.14.0, which changes the `goimports` version that `vet.sh -install` installs. It looks like a merge-resolution accident.
- **Fix:** restore v0.17.0 and re-tidy.

**4. Commit history** (process, not code)
- **Standard:** `CONTRIBUTING.md`: "clean commit history" and "meaningful commit messages".
- **Why it matters:** the range has merge commits, repeated refactor and tidy commits, and "resolve conflicts and add changes".
- **Fix:** rebase and squash.

### Behavioural bugs found while checking

**5. The load-report error always prints `<nil>`** (`xds/internal/xdsclient/transport/loadreport.go:174-175`)
- **Problem:** the `CheckValid()` result is thrown away. The message formats the earlier `err` from `stream.Recv()`, which must be nil at that point.
- **Verified:** by reading the control flow.
- **Fix:** `if err := rInterval.CheckValid(); err != nil { ... }`

**6. Very large durations are now silently clamped** (`balancer/rls/config.go:310`, `xds/internal/xdsclient/transport/loadreport.go:174-177`)
- **Problem:** the old `ptypes.Duration` returned an error for values that overflow `time.Duration` (about 292 years). `CheckValid()` allows up to about 10,000 years, and `AsDuration()` clamps the result.
- **Verified:** against the `ptypes` source in the module cache and the documented behaviour of the new methods; not run.
- **Fix:** add an explicit range check, shared by both sites if practical.

### Judgement calls (smells)

- **Possible Duplicated Code** (`internal/pretty/pretty.go:39-61`): both message cases now build `protojson.MarshalOptions`, marshal, and fall back the same way. Convert v1 to v2 and share one helper. The only option difference, `Multiline`, is already implied by `Indent`.
- **Possible Duplicated Code** (`balancer/rls/config.go`, `xds/internal/xdsclient/transport/loadreport.go`): the "`CheckValid` then `AsDuration`" sequence replaces the single `ptypes.Duration` call in both. One helper would also cover findings 5 and 6.
- **Fragile test dependency** (`status/status_test.go:412`): `protoimpl.X.NewError("invalid empty type URL")` depends on a package whose own docs say it "should only ever be imported by generated messages". It also pins a third-party error string. Assert that an error occurred instead. This rule is the dependency's, not this repo's.
- **Possible Mysterious Name** (`xds/internal/httpfilter/fault/fault_test.go:509` and `:574`): `lis` holds the `Any` wrapping the HTTP connection manager, not a listener. Something like `apiListenerAny` would be clearer.

The clone is unchanged. The full test suite and `vet.sh` were not run.

## Spec

No spec available, so the Spec reader was skipped. The packet's intent statement describes the pinned code and commit metadata, so it isn't an originating requirement. The commit messages reference no issue, and I found no matching spec under `docs/`, `specs/` or `.scratch/`.

---

**Summary:** Standards: 10 findings (4 documented-standard violations, 2 behavioural bugs, 4 judgement calls); the worst is that the default codec now rejects v1-only protobuf messages. Spec: skipped, no spec available.
