Zsh dispatch works when `source` runs after `compinit` (`compdef _rg rg` registers; verified with `zsh -f`).

`crates/core/flags/complete/rg.zsh:L441: 🟡 risk: sourcing before `compinit` still fails. `compdef` unset → falls through to `_rg "$@"` → `_arguments` error, same as #2956 (`zsh -f`: `_rg:341: command not found: _arguments`, rc=1). Run `_rg "$@"` only when `$funcstack[1] == _rg`; otherwise `compdef _rg rg` if defined, else no-op. Or document in FAQ that `source` must follow `compinit`.`

`crates/core/flags/complete/rg.zsh:L437-440: 🔵 nit: comment says "sourced by itself" only, but `|| ! $+functions[compdef]` branch also runs `_rg`. Reword to cover missing `compdef`.`

`FAQ.md:L135: 🔵 nit: `$ ` prompt prefix in zshrc snippet. Pasted literally, `$` runs as a command → "command not found: $". Drop `$ ` to match fpath block.`

`FAQ.md:L138: 🔵 nit: grammar. "Note though that while this approach is easier to setup, is generally slower" → "Note that while this approach is easier to set up, it is generally slower".`
