## Standards

No documented-standard violations or baseline smells found. The Standards reader also flagged a documentation error.

**FAQ.md:135** — The `.zshrc` example includes a literal `$ ` prompt. Pasting it into `.zshrc` makes Zsh try to run a command named `$`, so the completion script never loads. Remove the prompt to match the `fpath` example at line 128.

## Spec

**crates/core/flags/complete/rg.zsh:441–444** — Direct sourcing depends on initialization order. Issue #2956 says “The way I load many completions is by sourcing them in my `.zshrc`”. Before `compinit` defines `compdef`, the new condition calls `_rg "$@"` immediately. That reaches `_arguments` outside a completion function and can reproduce the reported error. Document that users must initialize completion first and place the `source` line after `compinit`.

**FAQ.md:135** — The PR test plan says `source <(rg --generate complete-zsh)`. The FAQ tells users to add `$ source <(rg --generate complete-zsh)` to `.zshrc`. Zsh treats `$` as the command, so copying the line verbatim fails. Remove the leading `$ `.

No scope creep found. Review was static because `zsh` was unavailable on `PATH` and the build-dependent completion test was unavailable.

**Summary** — Standards had 1 finding, the literal prompt in the startup snippet. Spec had 2 findings, with the undocumented dependency on `compinit` the most consequential.
