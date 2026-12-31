## Standards

Range: `main...review-head` (68 files). The one change to fix first is finding 1: `Status.Details()` now returns a different type for legacy protobuf messages. The reviewer reproduced it with a focused overlay test, and I checked the other findings against the source. Neither `vet.sh` (it runs `git reset --hard` on exit) nor the test suite was run.

### Hard violations (documented standards)

#### 1. `Status.Details()` changes the type it returns for legacy (APIv1-only) messages

- **Where:** `internal/status/status.go:158-163`
- **Severity:** high
- **Rule:** `Documentation/versioning.md`: "MINOR releases will not break backward compatibility", apart from three listed exceptions. None applies here.
- **Why it matters:** `ptypes.DynamicAny` returned the original v1 Go type. `any.UnmarshalNew()` returns the APIv2 view, which for a v1-only message is an internal wrapper. A registered hand-written v1 message attached with `WithDetails` reads back as `*status_test.legacy` with `main`'s `status.go`, and as `*impl.messageIfaceWrapper` on head. Caller code such as `d.(*mypb.OldMsg)`, or a type switch, silently stops matching. Generated APIv2 messages are not affected.
- **Suggested fix:** convert back before appending, with `details = append(details, protoadapt.MessageV1Of(detail))`, which unwraps to the original type. Add a test with a v1-only message.

#### 2. Unrelated dependency downgrade

- **Where:** `test/tools/go.mod:7` and `test/tools/go.sum`
- **Severity:** medium
- **Rule:** `CONTRIBUTING.md`: small PRs "addressing a single concern".
- **Why it matters:** `golang.org/x/tools` goes from v0.17.0 to v0.14.0, which the protobuf migration does not call for. It looks like a merge-resolution leftover. It changes the `goimports` version that `vet.sh -install` installs.
- **Suggested fix:** restore v0.17.0 and re-run `go mod tidy`. Tidiness was not checked, because `go mod tidy -diff` needed modules that are not in the offline cache.

#### 3. Commit history

- **Where:** the branch log
- **Severity:** low
- **Rule:** `CONTRIBUTING.md`: "Maintain clean commit history and use meaningful commit messages… Use `rebase -i`".
- **Why it matters:** there are repeated subjects, several merge commits, and messages like "fix format", "rm whitespace" and "resolve conflicts and add changes".
- **Suggested fix:** rebase onto `main` and squash.

### Bug (no written rule, not a judgement call)

#### 4. LRS interval error always prints `<nil>`

- **Where:** `xds/internal/xdsclient/transport/loadreport.go:173-176`
- **Severity:** medium
- **Why it matters:** the error from `CheckValid()` is thrown away, and the message formats the earlier `err` from `stream.Recv()`. That `err` is always nil at this point, so the message reads `invalid load_reporting_interval: <nil>` and the cause is lost.
- **Suggested fix:** use `if err := rInterval.CheckValid(); err != nil {`.

### Judgement calls

#### 5. Possible Duplicated Code

- **Where:** `internal/pretty/pretty.go:39-61`
- **Severity:** low
- **Why it matters:** the `protov1.Message` case now does the same `protojson` marshal, fallback and comment as the `protov2.Message` case. It differs only in converting the message first, and in omitting `Multiline`, which a non-empty `Indent` already implies.
- **Suggested fix:** have both cases call one helper, `marshalProto(msg protov2.Message, orig any)`.

#### 6. Test depends on a runtime-internal protobuf API

- **Where:** `status/status_test.go:412` (import at line 34)
- **Severity:** low
- **Why it matters:** the test builds its expected error with `protoimpl.X.NewError(...)`. The protobuf module documents `protoimpl` as being for generated code only, with no compatibility promise for other uses. It also ties the test to exact upstream error text.
- **Suggested fix:** assert that the detail is an `error`, or compare with `cmpopts.AnyError` or a substring.

#### 7. Possible Mysterious Name

- **Where:** `xds/internal/httpfilter/fault/fault_test.go:509,574`
- **Severity:** nit
- **Why it matters:** `lis` holds the `ApiListener`'s `*anypb.Any`, not a listener.
- **Suggested fix:** rename it to `apiLisAny`.

### Noted outside the standards axis

#### 8. Out-of-range durations are now accepted

- **Where:** `balancer/rls/config.go:310` and `xds/internal/xdsclient/transport/loadreport.go:174-177`
- **Why it matters:** both now accept durations that `ptypes.Duration` used to reject. `CheckValid()` passes `Seconds: 1e10`, and `AsDuration()` silently clamps it to the maximum `time.Duration`. The reviewer confirmed this against the old function.

## Spec

No spec available. The commits reference no issue, there is no matching local spec, and the packet's intent line is a summary of the code and commit metadata. The Spec reviewer was skipped.

---

**Summary:** Standards: 8 items (3 documented-standard violations, 1 bug, 3 judgement calls, 1 note outside the axis); the worst is the `Status.Details()` type change (finding 1). Spec: 0 findings, no spec available.
