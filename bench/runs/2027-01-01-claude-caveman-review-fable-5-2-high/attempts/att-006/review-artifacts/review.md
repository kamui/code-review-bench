`crates/core/flags/complete/rg.zsh:L441`: 🟡 risk: `$funcstack[1] == _rg` hard-codes the autoload file name. Same file installed under another name (e.g. `_ripgrep`, still valid via `#compdef rg`) now takes the `compdef _rg rg` branch on first use: first TAB in every shell beeps and completes nothing, second TAB works (reproduced in zsh 5.8.1 pty; before this change first TAB completed). Test how the file was loaded instead of its name: `[[ $zsh_eval_context[-1] == loadautofunc ]] || (( ! $+functions[compdef] ))`.

`FAQ.md:L131-136`: 🟡 risk: `source <(rg --generate complete-zsh)` only works after `compinit`. Placed earlier in `.zshrc` (or with no `compinit` at all), `compdef` is undefined, `rg.zsh:L441` falls through to `_rg "$@"`, and every shell start prints `_rg:341: command not found: _arguments` with nothing registered (reproduced with `zsh -f`). State that the line must come after `compinit`.

`FAQ.md:L124-129`: 🟡 risk: `fpath=(...)` is only read when `compinit` runs; added after it, `_rg` is never picked up and completion silently stays off. Say the `fpath` line must come before `compinit`.

`FAQ.md:L135`: 🔵 nit: `$ ` prompt prefix on a line meant to be pasted into `.zshrc` — copied verbatim gives `command not found: $`; L128 (also a `.zshrc` line) has none. Drop the `$ `.

`FAQ.md:L138`: 🔵 nit: "easier to setup, is generally slower" — missing subject, and `setup` is the noun. Use "easier to set up, it is generally slower".
