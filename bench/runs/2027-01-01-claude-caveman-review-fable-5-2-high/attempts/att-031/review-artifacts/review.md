Clean change. `noteLengthLimit` matches `validation.NoteLengthLimit` (1024), nothing left in `pkg/scheduler` imports `pkg/apis/core/validation`, and the package builds. One nit:

commit d9cf69d74a2 message: 🔵 nit: leftover `# Conflicts:` / `#	pkg/scheduler/schedule_one.go` lines from a rebase. Amend the message to drop them.
