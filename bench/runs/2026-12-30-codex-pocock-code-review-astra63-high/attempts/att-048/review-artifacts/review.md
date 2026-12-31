## Standards

No documented standards violations or Fowler code smells found in either file.

## Spec

**Document when to run `compinit`** (`crates/core/flags/complete/rg.zsh:441–442`, `FAQ.md:124–135`). Issue #2956 says, “The way I load many completions is by sourcing them in my `.zshrc`.” Before `compinit` defines `compdef`, sourcing the script runs `_rg` immediately and fails with `command not found: _arguments`. The FAQ should tell users to source the generated script **after** `compinit`. For the file-based method, add the directory to `fpath` **before** `compinit` so it can discover `_rg`.

**Remove the prompt marker from the `.zshrc` example** (`FAQ.md:135`). Issue #2956 shows `$ source <(rg --generate=complete-zsh)` at a shell prompt. The FAQ tells users to paste the line into `.zshrc`, where the leading `$` causes `command not found: $` even after `compinit`. Use `source <(rg --generate complete-zsh)`.

I found no scope creep. In interactive Zsh 5.9, both loading methods completed `rg --generate=complete-zs<Tab>` to `rg --generate=complete-zsh` with the correct initialization order. I reproduced both errors above using the checked-in template with the generator’s encoding substitution. The Rust build and `ci/test-complete` were unavailable.

**Summary** — Standards had 0 findings. Spec had 2 findings. The most important was the missing `compinit` ordering guidance.
