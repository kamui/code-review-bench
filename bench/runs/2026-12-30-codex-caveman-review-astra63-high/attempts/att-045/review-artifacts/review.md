crates/core/flags/complete/rg.zsh:L441: 🟡 risk: Sourcing before `compinit` calls `_rg` and fails with `command not found: _arguments`. Limit the missing-`compdef` fallback to `_RG_COMPLETE_LIST_ARGS` and document that `source` must follow `compinit`.
FAQ.md:L128: 🟡 risk: Adding `~/.zsh-complete` to `fpath` after `compinit` leaves the new `_rg` unregistered. Show the `fpath` assignment before `autoload -Uz compinit && compinit`.
FAQ.md:L135: 🔴 bug: Pasting this line into `.zshrc` makes zsh run `$` as a command, so `source` never runs. Remove the leading `$ ` prompt.
FAQ.md:L138: 🔵 nit: The sentence uses `setup` as a verb and lacks a subject for `is generally slower`. Use “This approach is easier to set up, but it slows shell startup.”
