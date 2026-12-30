## Standards

No applicable documented-standard violations or substantive baseline smells found.

## Spec

**[P2] Handle sourcing before completion initialization** — `crates/core/flags/complete/rg.zsh:441-442`

The issue asks to source the generated script from `.zshrc`, but if that happens before `compinit`, `compdef` is unavailable and this branch calls `_rg` immediately. That reproduces the original completion-function error and does not register the completion. Ensure the documented sourcing path runs after completion initialization, or support registration when initialization occurs later, while preserving the existing test harness behavior.

**[P2] Place the completion directory before `compinit`** — `FAQ.md:124-128`

The new file-based instructions say to add the directory to `.zshrc` but do not say it must precede `compinit`. If a user adds it after an existing `compinit`, the completion system has already scanned `fpath`, so it will not register the newly generated `_rg` file. Tell users to add the directory before `compinit` runs.

Verification: zsh was unavailable, so the initialization-order findings were reviewed statically.

Standards: 0 findings. Spec: 2 findings; worst severity P2.
