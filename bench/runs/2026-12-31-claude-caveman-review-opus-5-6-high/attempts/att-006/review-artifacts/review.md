FAQ.md:L135: 🔴 bug: leading `$ ` is a prompt marker, but the text says to add this line to `.zshrc`. Pasted as is, zsh prints `command not found: $` and no completions load. Drop the `$ `, matching the `fpath=` snippet at L128.

FAQ.md:L131-136: 🟡 risk: no mention that `source <(rg --generate complete-zsh)` must run after `compinit`. Before it, `compdef` is undefined, so `rg.zsh:L441` calls `_rg` directly, prints `command not found: _arguments`, and never registers completion. Say "after `compinit` is called" and show `autoload -Uz compinit && compinit` above the `source` line.

FAQ.md:L124-129: 🟡 risk: no mention that `fpath` must be set before `compinit`. `compinit` scans `fpath` once, so appending this to the end of an existing `.zshrc` leaves `rg` completion unregistered with no error. Say "before `compinit` is called".

FAQ.md:L138-139: 🔵 nit: "is generally slower" has no subject, and "easier to setup" needs the verb form. Use "while this approach is easier to set up, it is generally slower than the previous method".
