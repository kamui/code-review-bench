FAQ.md:L128: 🔴 bug: `compinit` misses `_rg` if the directory is added to `fpath` after initialization. Place the `fpath` assignment before `compinit` and show `autoload -Uz compinit && compinit` for fresh setups.

FAQ.md:L135: 🔴 bug: Pasting `$ source` into `.zshrc` runs a command named `$`. Before `compinit`, sourcing calls `_rg` directly because `compdef` is missing. Show `source <(rg --generate complete-zsh)` after `compinit` without the prompt.
