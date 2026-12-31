## Standards

No documented-standard violations or baseline smells found in either file.

## Spec

- **Partial support for `.zshrc` sourcing** at [rg.zsh:441](crates/core/flags/complete/rg.zsh:441). The issue says “The way I load many completions is by sourcing them in my `.zshrc`”. If the script runs before `compinit`, the missing `compdef` triggers `_rg "$@"` and reaches `_arguments` outside completion, reproducing the reported error. Document that `compinit` must run before `source` and reserve direct invocation for completion or the existing `_RG_COMPLETE_LIST_ARGS` test mode.

- **The startup example fails when copied** at [FAQ.md:135](FAQ.md:135). The PR test plan calls for `source <(rg --generate complete-zsh)`. The `.zshrc` example includes a literal `$` prompt, so zsh tries to execute `$`. Remove the prompt from the example.

No scope creep found. I reviewed the shell behavior statically because `zsh` was unavailable on `PATH`.

**Summary** — Standards: 0 findings. Spec: 2 findings. The most consequential is that sourcing before `compinit` still triggers the original error.
