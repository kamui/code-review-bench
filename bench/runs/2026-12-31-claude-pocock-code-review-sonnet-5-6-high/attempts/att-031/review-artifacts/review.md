# Code review: `main...review-head`

Fixed point `6bb42350227`, head `d9cf69d74a2`: one commit, two files. No issue is linked, so the Spec axis used the author's commit message as the stated intent.

## Standards

No hard violations of documented standards, and no baseline smells worth raising.

- **`pkg/scheduler/.import-restrictions`:** removing the `pkg/apis/core/validation` allow entry follows the file's rule, "Allow only specific k8s.io/kubernetes dependencies currently used". No import of that package is left in `pkg/scheduler`, and the catch-all `^k8s[.]io/kubernetes` forbid rule now stops it from coming back.
- **Duplicated Code (considered, not reported):** `noteLengthLimit = 1024` (`pkg/scheduler/schedule_one.go:61`) repeats `NoteLengthLimit` (`pkg/apis/core/validation/events.go:37`). The copy is deliberate, and its comment names the source and explains why a stale value is safe.
- **Linters:** not run.

**Nit (commit message, no file or line):** the message body of `d9cf69d74a2` ends with leftover conflict text, `# Conflicts:` followed by `#	pkg/scheduler/schedule_one.go`. This is not a breach of a documented standard or a baseline smell, but it would put noise into the permanent history. Reword the commit and drop those two lines.

## Spec

No findings on the code. Nothing the stated intent requires is missing, nothing in the diff goes beyond it, and nothing looks implemented wrongly.

- **Only use of the import:** on `main`, the sole use was `validation.NoteLengthLimit` in `schedule_one.go`. On the head, `go list` over `./pkg/scheduler/...`, including test imports, finds no direct importer. The validation package is also gone from the non-test dependency graph.
- **Value:** the local `1024` matches `events.go:37`.
- **"Safe even if stale":** this holds. The server checks `len(event.Message)` at `events.go:183` (when `EventTime` is set), the same byte measure the scheduler truncates by. A stale copy would be unsafe only if the server limit were lowered.
- **Behaviour:** `truncateMessage` keeps the same threshold, `" ..."` suffix and slicing.
- **Tests:** `go test ./pkg/scheduler/ -run 'ScheduleOne|SchedulingFailure|ScheduleAndBind|ScheduleWithPod'` passed. The rest of the suite and `import-boss` were not run.

**Nit (commit message, no file or line):** the message of `d9cf69d74a2` ends with leftover git conflict text, `# Conflicts:` / `#	pkg/scheduler/schedule_one.go`, right after the spec line "Part of removal of k/k imports in pkg/scheduler to support move to staging." It is cosmetic, but it would go into permanent history. Reword the commit to drop those two lines. The diff itself has no conflict residue.

---

**Summary:** Standards: 1 finding, worst is the leftover `# Conflicts:` text in the commit message (nit). Spec: 1 finding, worst is that same leftover text (nit), reported independently by both readers.
