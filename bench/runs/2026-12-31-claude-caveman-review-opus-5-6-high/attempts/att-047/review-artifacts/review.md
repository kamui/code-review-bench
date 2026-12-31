No code findings. `noteLengthLimit` matches `validation.NoteLengthLimit` (1024), truncation logic is unchanged, and nothing under `pkg/scheduler` still imports the package dropped from `.import-restrictions`.

commit d9cf69d74a2 (message): 🔵 nit: leftover `# Conflicts: # pkg/scheduler/schedule_one.go` from conflict resolution in the body. Amend to drop both lines.
