## Standards

No documented-standard violations or baseline smell findings. The changed zsh code follows the file’s two-space indentation convention, and the FAQ edits introduce no documented code-standard issue.

## Spec

- **[P2] Avoid invoking `_rg` when direct sourcing without `compdef`** — `crates/core/flags/complete/rg.zsh:441-444`

  The packet requires that the exact command `source <(rg --generate=complete-zsh)` work, and reports that sourcing previously failed with `_arguments:comparguments:327: can only be called from completion function`. When `compdef` is unavailable, this branch calls `_rg "$@"` while the file is being sourced, which executes the completion function outside a completion context and can reproduce that failure. Avoid invoking `_rg` in the direct-source case when `compdef` is unavailable.

## Summary

Standards: 0 findings. Spec: 1 finding (P2; dynamic sourcing can still fail before `compdef` is initialized).
