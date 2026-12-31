## Review: Kubernetes #141463 — Remove the scheduler’s core validation import

### Context

Reviewed `main...review-head` at `d9cf69d74a25a209e79c7061ff86a14ab4b4b634` against merge base `6bb42350227f0a714f4730165e7ba622c69bd99e`. The checkout was clean before and after verification. The change removes a direct dependency in preparation for moving the scheduler to staging.

### Findings

No regressions or required changes found.

### Correctness

The local limit in `pkg/scheduler/schedule_one.go:58–61` matches the 1,024-byte limit enforced in `pkg/apis/core/validation/events.go:37,183–184`. The helper still preserves messages through 1,024 bytes and appends `" ..."` to the first 1,020 bytes of longer messages. The pod condition still receives the full message.

### Readability & Simplicity

The constant’s comment identifies its source and explains why retaining the current limit is safe if the API later accepts longer notes.

### Architecture

Removing the exception in `pkg/scheduler/.import-restrictions` lets the existing catch-all rule reject future direct imports of core validation. No scheduler package still imports it directly.

### Security

The change preserves server-side validation and introduces no new input path or trust boundary.

### Performance

The comparison and slice use the same byte counts as before. The change adds no runtime work.

### Verification

- The initial combined Go test run reached the five-minute limit. The scheduler package then passed `go test -vet=off`, `go build` and `go vet` separately.
- The scheduler-wide import check (`go run ./cmd/import-boss ./pkg/scheduler/...`) and `git diff --check main...review-head` passed.
- Existing scheduler tests check the event reason without asserting the exact note cutoff. This predates the PR. A temporary test-only Go overlay passed for inputs of 0, 1, 1,023, 1,024, 1,025 and 8,192 bytes.
- I skipped condition inversion because the PR adds no new condition and the task did not explicitly authorize testing a modified disposable copy.

### Verdict

**Approve** — Ready to merge.
