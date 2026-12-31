## Standards

No findings. No documented standards files were found, and no applicable smell-baseline issue was identified.

## Spec

### [P2] Avoid invoking `_rg` when sourced before `compinit` — `crates/core/flags/complete/rg.zsh:441`

When this file is sourced while `compdef` is unavailable, this branch immediately calls `_rg` at top level. `_rg` uses completion-only helpers such as `_arguments`, so `source <(rg --generate=complete-zsh)` still produces the reported “can only be called from completion function” error in shells where completion initialization has not run yet. The FAQ recommends adding this command to `.zshrc` without documenting a prerequisite. Skip the top-level call in this case; keep direct invocation for the completion function path.

The dynamic source command can still fail if it runs before `compinit` has defined `compdef`; otherwise, the requested behavior and FAQ documentation are covered.

Summary: Standards: 0 findings. Spec: 1 finding; worst issue is the conditional P2 source failure above.
