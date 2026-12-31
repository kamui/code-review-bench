FAQ.md:L135: 🔴 bug: leading `$ ` in a line users are told to paste into `.zshrc`. zsh fails with `command not found: $` and `rg` completion never registers. Drop the `$ `, matching the `fpath=` block at L128.

FAQ.md:L130-136: 🟡 risk: `source <(...)` only works after `compinit`, and the FAQ doesn't say so. Before it, `compdef` is undefined, so `rg.zsh:L441` runs `_rg` immediately: `_rg:341: command not found: _arguments`, nothing registered. State that the line must come after `autoload -Uz compinit && compinit`.

FAQ.md:L124-129: 🟡 risk: `fpath` must be set before `compinit`, and the FAQ doesn't say so. Appended to the end of a typical `.zshrc`, `_rg` is never scanned and completion silently doesn't work. Say "before `compinit` runs" and show `autoload -Uz compinit && compinit` after the `fpath=` line.

FAQ.md:L138: 🔵 nit: missing subject and noun used as verb in "easier to setup, is generally slower". Change to "easier to set up, it is generally slower".
