## Standards

**Conditional violation of the test helper’s contract** — `crates/core/flags/complete/rg.zsh:441–444`. `ci/test-complete:13–16` documents that `_RG_COMPLETE_LIST_ARGS=1 source $1` should print the argument specs and return. When `compdef` is already defined, sourcing the script registers `_rg` and skips the dump at `rg.zsh:345–350`. The standalone CI script does not initialize `compdef` itself. Check the explicit `_RG_COMPLETE_LIST_ARGS` flag before deciding whether to register `_rg`.

No other documented violations or baseline code smells found.

## Spec

**Direct sourcing depends on initialization order** — `crates/core/flags/complete/rg.zsh:441–444`, `FAQ.md:124–135`. Issue #2956 says “The way I load many completions is by sourcing them in my `.zshrc`”. Before `compinit` defines `compdef`, sourcing the script still calls `_rg` immediately. It reaches `_arguments` outside a completion and never registers `rg`. Document that the `fpath` change belongs before `compinit` and the `source` command belongs after it. If changing the fallback, preserve the explicit `_RG_COMPLETE_LIST_ARGS` path used by `ci/test-complete:16`.

**Remove the shell prompt from the `.zshrc` example** — `FAQ.md:135`. Issue #2956 asks for “sourcing them in my `.zshrc`”. Pasting the snippet as written makes zsh try to run a command named `$`. Use `source <(rg --generate complete-zsh)` without the prompt, consistent with the adjacent `fpath` snippet.

No unrelated scope changes found. This was a static review because `zsh` was unavailable on `PATH`.

**Summary** — Standards had 1 finding about the skipped argument dump. Spec had 2 findings, with the missing `compinit` ordering guidance the most consequential.
