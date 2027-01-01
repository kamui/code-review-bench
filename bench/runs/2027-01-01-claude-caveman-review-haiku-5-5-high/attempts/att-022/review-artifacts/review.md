crates/core/flags/complete/rg.zsh:L441: 🟡 risk: sourcing before `compinit` still fails. `compdef` unset → `_rg "$@"` runs → `_arguments` error, same as #2956 (reproduced with `zsh -f`). Fix: call `_rg` only in completion context (guard on `$+functions[_arguments]`), or document that the `source` line must follow `compinit`.

FAQ.md:L135: 🟡 risk: `$ ` prompt copied into `.zshrc` → zsh runs `$` → `command not found`. No note that it must follow `compinit` (see rg.zsh:L441). Fix: drop `$ `, add "place after `compinit`".

FAQ.md:L138: 🔵 nit: broken sentence "while this approach is easier to setup, is generally slower". Fix: "Note that while this approach is easier to set up, it is generally slower…".
