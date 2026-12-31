crates/core/flags/complete/rg.zsh:L441-444: 🟡 risk: After `compinit`, `_RG_COMPLETE_LIST_ARGS=1 source ./rg.zsh` registers `rg` and prints zero specs instead of 341. Run `_rg` for autoload or explicit listing mode, then use `elif (( $+functions[compdef] ))` for registration.

FAQ.md:L124-135: 🔴 bug: Adding the directory after `compinit` leaves `rg` unregistered, while sourcing before `compinit` fails with `command not found: _arguments`. Show `autoload -Uz compinit && compinit` and place the `fpath` assignment before it or the `source` command after it.

FAQ.md:L135: 🔴 bug: Pasting this line into `.zshrc` runs `$` as a command. Drop the prompt prefix so the line reads `source <(rg --generate complete-zsh)`.

FAQ.md:L138-139: 🔵 nit: “Easier to setup” uses the noun form and “is generally slower” lacks a subject. Use “This approach is easier to set up but generally slows shell startup.”
