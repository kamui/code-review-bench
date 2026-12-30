FAQ.md:L128: Adding to `fpath` after `compinit` leaves `_rg` undiscovered. Put the `fpath` assignment before `autoload -Uz compinit && compinit` in `.zshrc`.
FAQ.md:L135: Pasting the leading `$` into `.zshrc` runs `$` as a command. Remove the prompt prefix.
FAQ.md:L135: Sourcing before `compinit` calls `_rg` outside completion because `compdef` is missing. Place `source <(rg --generate complete-zsh)` after `compinit` in `.zshrc`.
