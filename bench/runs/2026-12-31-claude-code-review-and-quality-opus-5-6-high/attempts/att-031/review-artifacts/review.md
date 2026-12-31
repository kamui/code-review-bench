## Review: scheduler: replace pkg/apis/core/validation dependency with local const (#141463)

**Verdict: Approve.** The change preserves behavior and removes the import it set out to remove. There are no required changes: one optional test suggestion, one commit-message nit, and one pre-existing issue for information.

**Reviewed ref:** `review-head` at `d9cf69d74a25a209e79c7061ff86a14ab4b4b634`, against `main` at `6bb42350227f0a714f4730165e7ba622c69bd99e`. The checkout was clean before and after the review.

### Findings

1. **Optional:** `pkg/scheduler/schedule_one.go:61` (also `851-858`): no test in the `pkg/scheduler` package pins the new literal. I changed `noteLengthLimit` from `1024` to `4096` and the full package suite stayed green. No test there sends a message over the limit, and the two test uses of `truncateMessage` (`schedule_one_test.go:2098`, `5062`) only build event text with it.

The missing coverage predates this PR. It matters more now because the value used to come from the validation package and could not be wrong, whereas now nothing but the comment ties it to the API limit. If it were ever raised by mistake, the API server would reject long `FailedScheduling` events sent through `events.k8s.io/v1`.

Suggested fix: add a small `TestTruncateMessage` with lengths 1023, 1024 and 1025. Assert that the first two are unchanged and the third comes back as exactly 1024 bytes ending in `" ..."`. Use a literal `1024` in the test, since importing the validation package is now forbidden there too.

2. **Nit:** Commit message of `d9cf69d74a2`: it ends with leftover merge text, `# Conflicts:` / `#	pkg/scheduler/schedule_one.go`. Amend the commit to drop those two lines so they don't land in history.

3. **FYI** (pre-existing, not caused by this PR): `pkg/scheduler/schedule_one.go:839`: `msg` is passed to `Eventf` as the format string, and the recorder runs `fmt.Sprintf(note, args...)` on it (`staging/src/k8s.io/client-go/tools/events/event_recorder.go:74`). A literal `%` in the message is therefore garbled, and the text can grow after truncation. In a probe, a 1024-byte note containing eight `%2F` sequences became 1096 bytes, which is over the API limit. Scheduler extender errors are one possible source, because they include the extender URL (`pkg/scheduler/extender.go:421`).

The same line is on `main`. A follow-up could pass `"%s", msg` instead.

### Five axes

- **Correctness:** The local value matches `validation.NoteLengthLimit` (1024, `pkg/apis/core/validation/events.go:37`), and the truncation logic is otherwise unchanged. A temporary boundary test at 0, 1, 1023, 1024, 1025 and 5000 bytes passed. The reasoning in the comment holds: if the API limit is raised later, the scheduler only truncates earlier than it needs to.
- **Readability:** The constant is well named, and its comment says where the value comes from and why a copy is safe. Dropping the local variable `max` also stops shadowing the Go builtin.
- **Architecture:** Copying one integer is a reasonable price for dropping a large internal package ahead of the move to staging. The non-test `pkg/scheduler` package no longer depends on core validation, even transitively. Some test builds under `pkg/scheduler/...` still pull it in indirectly, which the import rules allow.
- **Security:** No new inputs, permissions or dependencies.
- **Performance:** No runtime effect.

No dead code is left behind: `validation.NoteLengthLimit` is still used by event validation.

### Verification

| Check | Result |
|---|---|
| Build `./pkg/scheduler/...` and `./cmd/kube-scheduler` | Pass |
| `go test ./pkg/scheduler` | Pass (29.6s) |
| `go vet ./pkg/scheduler`, and `gofmt` on the changed Go file | Clean |
| `import-boss` on `./pkg/scheduler/...` | Pass |
| `import-boss` with the old import added back | Rejected, as intended |
| Mutation: invert `len(message) <= noteLengthLimit` | Caught (tests panic) |
| Mutation: change the limit to `4096` | **Not caught** (finding 1) |

The mutations and temporary tests used Go build overlays stored in the private work directory, so the clone was not modified. I did not run the subpackage tests under `pkg/scheduler/`, the integration or e2e tests, or the full Kubernetes suite. The packet does not say what testing the author did.

### Recommendation

- [x] **Approve**: ready to merge
- [ ] **Request changes**
