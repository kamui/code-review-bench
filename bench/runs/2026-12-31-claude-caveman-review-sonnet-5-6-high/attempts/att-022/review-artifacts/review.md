`crates/core/flags/complete/rg.zsh:L441-445: 🟡 risk:` sourcing before `compinit` (no `compdef` yet) still calls `_rg` and errors at shell startup (`command not found: _arguments`, status 1). Run `_rg "$@"` only if `$funcstack[1] == _rg` or `-n ${_RG_COMPLETE_LIST_ARGS-}` (for `ci/test-complete`); `elif (( $+functions[compdef] ))`, run `compdef _rg rg`.

`FAQ.md:L124-135: 🟡 risk:` order relative to `compinit` not stated. `fpath=(...)` added after `compinit` isn't picked up; `source <(...)` before it errors. Say: put `fpath` line before `compinit`, `source` line after it.

`FAQ.md:L135: 🟡 risk:` line is meant for `.zshrc` but starts with `$ `; pasted as-is gives `command not found: $`. Drop the prompt, as in the `fpath` snippet.

`FAQ.md:L138-139: 🔵 nit:` "easier to setup, is generally slower" is missing a subject. Use "easier to set up, it is generally slower".
