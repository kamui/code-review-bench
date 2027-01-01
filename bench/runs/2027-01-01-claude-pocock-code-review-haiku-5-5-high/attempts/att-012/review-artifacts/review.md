# Code review: `main...review-head` (grpc/grpc-go#6919)

Fixed point: `main` (5051eeae). Head: `review-head` (b8374114). Diffstat: 68 files changed, 165 insertions(+), 174 deletions(-). No untracked files.
Spec source: the packet's PR intent statement ("The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository."). No originating issue text was included.
Line correction: the `rInterval` line in `xds/internal/xdsclient/transport/loadreport.go` is line 173 in the new file (the readers reported 170). The findings below use 173.

## Standards

### 1. Messy commit history not cleaned up before review

- **Axis:** standards
- **File:** n/a (commit range `main..review-head`)
- **Line:** n/a
- **Severity:** hard
- **Standard:** CONTRIBUTING.md, "Guidelines for Pull Requests": "Maintain **clean commit history** and use **meaningful commit messages**. PRs with messy commit history are difficult to review and won't be merged. Use `rebase -i upstream/master` to curate your commit history…"
- **Quote:** Subjects such as `tidy` (×3), `rm whitespace`, `fix format`, `add newline at EOF`, `nix newlines`, `add sum file`, `rm unused import`, `resolve conflicts and add changes` (HEAD). Five `Merge branch 'master' into remove_old_proto_pkg` merges. Identical subjects appear twice: `move from github.com/golang/protobuf to google.golang.org/protobuf/proto` (da3facf0, 47c76efe), `Simplify CheckValid` (9c948d08, fa6e9304), `revert changes in channelz` (58ad782d, f58f647d), and `refactor durationToSecUsec` (several copies).
- **Why it matters:** The same patches are present more than once, which the repo's own rule names as grounds for refusing the merge. Reviewers have to read the churn to find the real change.
- **Fix:** Squash into a few meaningful commits on top of `main`, for example one per concern (protobuf import migration, test/tools deps), and drop the duplicate and whitespace-only commits.

### 2. Unrelated dependency downgrade bundled into a protobuf migration

- **Axis:** standards
- **File:** `test/tools/go.mod` (hunk start)
- **Line:** 4 (`go.mod`); see also `test/tools/go.sum` line 2
- **Severity:** hard
- **Standard:** CONTRIBUTING.md, "Guidelines for Pull Requests": "Create **small PRs** that are narrowly focused on **addressing a single concern**."
- **Quote:** `-	golang.org/x/tools v0.17.0` / `+	golang.org/x/tools v0.14.0`, and in go.sum `-golang.org/x/sync v0.6.0 h1:…` / `+golang.org/x/sync v0.4.0 h1:…`, plus `golang.org/x/sys v0.13.0` added as indirect.
- **Why it matters:** Nothing in the protobuf migration requires moving `golang.org/x/tools` or `golang.org/x/sync` backwards. This is a dev-tool version regression that reviewers must evaluate separately. The conflict-resolution commit is the likely source.
- **Fix:** Restore `golang.org/x/tools v0.17.0` and its go.sum lines, and keep only the `google.golang.org/protobuf` direct requirement and the `protoc-gen-go` tools import change.

### 3. Duplicated two-line setup in the same test file, with a vague variable name

- **Axis:** standards
- **File:** `xds/internal/httpfilter/fault/fault_test.go`
- **Line:** 506 (second occurrence at 571)
- **Severity:** judgement
- **Smell:** Duplicated Code (with a Mysterious Name note)
- **Quote:** `+			lis := resources.Listeners[0].GetApiListener().GetApiListener()` / `+			err := lis.UnmarshalTo(hcm)`, and the same two lines again at hunk `@@ -570,7 +571,8 @@`.
- **Why it matters:** The identical shape was added at both sites. `lis` holds the `*anypb.Any` of the ApiListener, not a listener, so the name misstates what it holds. The accessor chain was already there before the change.
- **Fix:** Move the unmarshal into a small helper (for example `unmarshalHCM(t, resources)`) that both call sites use, and name the value for what it is, such as `apiListenerAny`.

### 4. Cryptic variable name in the LRS load-report path

- **Axis:** standards
- **File:** `xds/internal/xdsclient/transport/loadreport.go`
- **Line:** 173
- **Severity:** judgement
- **Smell:** Mysterious Name
- **Quote:** `+	rInterval := resp.GetLoadReportingInterval()`
- **Why it matters:** The `r` prefix does not say what it is, and the next line is `interval := rInterval.AsDuration()`, so the two names are hard to tell apart.
- **Fix:** Rename to `loadReportingInterval` (the proto field name) and keep `interval` for the `time.Duration`.

### 5. Exported method signature changed without the API-change consideration the repo asks for

- **Axis:** standards
- **File:** `internal/status/status.go`
- **Line:** 134
- **Severity:** judgement (the rule says "consider", so it is soft)
- **Standard:** CONTRIBUTING.md, "Guidelines for Pull Requests": "If you are suggesting a behavioral or API change, consider starting with a gRFC proposal."
- **Quote:** `-func (s *Status) WithDetails(details ...proto.Message) (*Status, error) {` / `+func (s *Status) WithDetails(details ...protoadapt.MessageV1) (*Status, error) {`
- **Why it matters:** The exported parameter type changes. It is structurally compatible for source callers, but the change is a public API change, and the branch has no PR description or note that records the decision.
- **Fix:** Keep the migration but add a PR description that explains the signature change and cites why it is source-compatible, or confirm the repo has already agreed to it.

---

Not a finding (outside this axis): `xds/internal/xdsclient/transport/loadreport.go:175`. The `if rInterval.CheckValid() != nil` branch formats `err`, which is the `stream.Recv()` error and is nil at that point, so the message drops the real validation error. Spec finding 1 covers this.

## Spec

Spec source: PR intent statement. Requirement quoted: "The change migrates protobuf imports and call sites to google.golang.org/protobuf across the repository."

### 1. Load-reporting interval error prints `<nil>` instead of the validation reason

- **Axis:** spec
- **Category:** c
- **File:** `xds/internal/xdsclient/transport/loadreport.go`
- **Line:** 173 (hunk start; the changed lines are 173–177)
- **Severity:** hard
- **Spec line:** "so the code compiles and behaves the same as before."
- **Hunk:**
  ```go
  rInterval := resp.GetLoadReportingInterval()
  if rInterval.CheckValid() != nil {
      return nil, 0, fmt.Errorf("invalid load_reporting_interval: %v", err)
  }
  interval := rInterval.AsDuration()
  ```
- **Why it matters:** `err` here is the outer `resp, err := stream.Recv()`, which is already nil. The `CheckValid()` error is discarded, so the message becomes `invalid load_reporting_interval: <nil>`. Before, `ptypes.Duration` returned the real reason. The code compiles, which is why this is easy to miss.
- **Suggested fix:** `if err := rInterval.CheckValid(); err != nil { return nil, 0, fmt.Errorf("invalid load_reporting_interval: %v", err) }`.

### 2. Codec rejects v1-only messages that it used to accept

- **Axis:** spec
- **Category:** c
- **File:** `encoding/proto/proto.go`
- **Line:** 23 (hunk start)
- **Severity:** judgement
- **Spec line:** "so the code compiles and behaves the same as before."
- **Hunk:** the import changes from `github.com/golang/protobuf/proto` to `google.golang.org/protobuf/proto`. `Marshal` and `Unmarshal` still do `vv, ok := v.(proto.Message)` and then `proto.Marshal(vv)` / `proto.Unmarshal(data, vv)`.
- **Why it matters:** The v1 `proto.Message` interface accepted any value with `Reset`/`String`/`ProtoMessage`. The v2 `proto.Message` requires `ProtoReflect()`. `internal/pretty/pretty.go` in this checkout calls `protov1.MessageV2` to adapt v1 values, which shows such values exist. Legacy-generated messages passed to the default codec would now fail with "failed to marshal, message is %T, want proto.Message". This is not verified by a test in this change.
- **Suggested fix:** Keep v1 acceptance by type-asserting on `protoadapt.MessageV1` and converting with `protoadapt.MessageV2Of`, or explicitly document the break.

### 3. `Status.Details()` returns a different error for an empty type URL

- **Axis:** spec
- **Category:** c
- **File:** `internal/status/status.go`
- **Line:** 155 (hunk start)
- **Severity:** judgement
- **Spec line:** "so the code compiles and behaves the same as before."
- **Hunk:** `detail, err := any.UnmarshalNew()` replaces `ptypes.UnmarshalAny(any, detail)`. The test expectation changes from `errors.New(`message type url "" is invalid`)` (old) to `protoimpl.X.NewError("invalid empty type URL")` (new), in `status/status_test.go` at line 409.
- **Why it matters:** Callers of `Details()` that inspect or log the error text see a different message. The test was edited to match the new text rather than keep the old behaviour.
- **Suggested fix:** Wrap the error to preserve the old message, or accept the text change and call it out in the PR.

### 4. `internal/pretty/pretty.go` still imports `github.com/golang/protobuf/proto`

- **Axis:** spec
- **Category:** a
- **File:** `internal/pretty/pretty.go`
- **Line:** 24 (hunk start; the remaining import is at line 26 in the new file)
- **Severity:** hard
- **Spec line:** "every use of the older github.com/golang/protobuf package (imports and call sites) in the repository should be moved to google.golang.org/protobuf equivalents"
- **Hunk:** `protov1 "github.com/golang/protobuf/proto"` is kept. The type switch `case protov1.Message:` and `protov1.MessageV2(ee)` also remain. The change only removed the `jsonpb` import.
- **Why it matters:** This file is touched by the diff, and the spec requires every use to move.
- **Suggested fix:** Use `protoadapt.MessageV1` in the type switch and `protoadapt.MessageV2Of(ee)` for the conversion, then drop the v1 import.

### 5. Seven untouched Go files still import `github.com/golang/protobuf`

- **Axis:** spec
- **Category:** a
- **Files and first import line (HEAD tree):**
  - `channelz/service/func_linux.go:24` (`ptypes`, `ptypes/duration`)
  - `channelz/service/service.go:26` (`ptypes`, `ptypes/wrappers`)
  - `channelz/service/service_sktopt_test.go:34`
  - `channelz/service/service_test.go:30`
  - `credentials/credentials.go:31` (`proto`)
  - `reflection/grpc_testing_not_regenerate/testv3.go:41` (`proto`)
  - `xds/internal/xdsclient/bootstrap/bootstrap.go:32` (`jsonpb`; its sibling `bootstrap_test.go` is touched)
- **Line:** as listed (first entry: 24)
- **Severity:** hard
- **Spec line:** "every use of the older github.com/golang/protobuf package (imports and call sites) in the repository should be moved"
- **Hunk:** No hunk; these files are not in the diff. A `git grep` of the HEAD tree found 8 Go files with the import path, including `internal/pretty/pretty.go` (finding 4). The non-Go hits are only `go.mod`/`go.sum` entries and a URL comment in `codegen.sh`.
- **Why it matters:** The spec covers every use in the repository, not only files the diff touched.
- **Suggested fix:** Move these seven files to `ptypes`→`*pb` types, `jsonpb`→`protojson`, and `proto`→`google.golang.org/protobuf/proto`, as the other hunks do.

### 6. Unrelated downgrade of `golang.org/x/tools` and go.sum churn in `test/tools`

- **Axis:** spec
- **Category:** b
- **File:** `test/tools/go.mod`
- **Line:** 4 (hunk start; the `x/tools` line is line 7)
- **Severity:** hard
- **Spec line:** "Nothing else is asked for."
- **Hunk:**
  ```
  -	golang.org/x/tools v0.17.0
  +	golang.org/x/tools v0.14.0
  +	google.golang.org/protobuf v1.32.0
  +	golang.org/x/sys v0.13.0 // indirect
  ```
  `test/tools/go.sum` also changes `golang.org/x/sync` from v0.6.0 to v0.4.0 and moves `x/tools` to v0.14.0.
- **Why it matters:** Moving the protobuf import does not require downgrading the `goimports` tool dependency. This changes the dev toolchain version with no link to the spec.
- **Suggested fix:** Keep `golang.org/x/tools v0.17.0` and its go.sum entries; only remove the `github.com/golang/protobuf` requirements.

### 7. Cosmetic import regrouping in an example

- **Axis:** spec
- **Category:** b
- **File:** `examples/route_guide/server/server.go`
- **Line:** 36
- **Severity:** nit
- **Spec line:** "Nothing else is asked for."
- **Hunk:** Blank lines in the import block are removed and `google.golang.org/protobuf/proto` is moved into the grpc import group.
- **Why it matters:** Harmless, but outside the migration itself.
- **Suggested fix:** Keep only the `proto` import line change.

---

### Unverified risk (not a finding)

In `xds/internal/xdsclient/transport/loadreport.go`, `CheckValid()` replaces `ptypes.Duration()`. If `durationpb.CheckValid()` is nil-safe and returns nil for a nil receiver, a missing `load_reporting_interval` would now be accepted as 0. `sendLoads` would then call `time.NewTicker(0)` at line 137, which panics. This was not verified against module source. Checking `durationpb`'s `CheckValid` nil handling would settle it.

### Checked, no finding

- `WithDetails(details ...protoadapt.MessageV1)` in `internal/status/status.go`: same method set as the old v1 `proto.Message`, so it is source-compatible.
- `balancer/rls/config.go` `convertDuration`: nil is handled before the call. Callers return on error and ignore the value.
- `internal/binarylog`: `timestamppb.Now()` and `durationpb.New()` match the old `ptypes` calls.
- Unused-import scan over changed Go files found nothing. This was a heuristic grep, not a compile.

### Counts per category

- **(a) missing or partial:** 2 (findings 4, 5)
- **(b) scope creep:** 2 (findings 6, 7)
- **(c) semantics changed:** 3 (findings 1, 2, 3)

---

## Per-axis summary

- **Standards:** 5 findings (2 hard, 3 judgement). Worst: #2, the unrelated `golang.org/x/tools` and `golang.org/x/sync` downgrade in `test/tools`.
- **Spec:** 7 findings (4 hard, 2 judgement, 1 nit). Worst: #1, the load-reporting interval error prints `<nil>` instead of the validation reason.

No verdict is given across axes.
