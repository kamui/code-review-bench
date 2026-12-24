# Review of ripgrep #2957: sourcing zsh completion dynamically

Range `79cbe89..855bfa6` (`FAQ.md`, `crates/core/flags/complete/rg.zsh`).

The main change works. I found no security issues, no feature-gate concerns and no problem with the packaged `_rg` install path. There are three low-priority problems, all about setting it up.

## Findings

### [P3] The `.zshrc` snippet for `source` includes a `$ ` prompt, so pasting it fails

`FAQ.md:131-136`

The text says to "add the following to your `$HOME/.zshrc` file", but the block reads `$ source <(rg --generate complete-zsh)`. The `fpath` block just above it, also meant for `.zshrc`, correctly has no prompt. Running the line as written in zsh gives `command not found: $` (exit 127). Anyone who copies the block into `.zshrc` gets that error on every shell start and no `rg` completions. Dropping the `$ ` fixes it.

### [P3] The recommended `fpath` method does not say the line must come before `compinit`

`FAQ.md:124-129`

The new text says to add `fpath=($HOME/.zsh-complete $fpath)` to `.zshrc`, with no word on where. `compinit` only registers the completion files that are on `fpath` when it runs. I confirmed that with the line before `compinit`, `_comps[rg]` is `_rg`, and with the line after it, `_comps[rg]` is unset. A user who appends the line to the end of a `.zshrc` that already calls `compinit` gets no `rg` completion and no error to explain why.

### [P3] Sourcing before `compinit` still fails at startup, and the FAQ does not state the order

`crates/core/flags/complete/rg.zsh:441-442`, `FAQ.md:131-136`

When `compdef` is not defined, the guard `(( ! $+functions[compdef] ))` runs `_rg "$@"` outside a completion context. So if `source <(rg --generate complete-zsh)` comes before `compinit`, or `compinit` is never called, the shell prints `_rg:341: command not found: _arguments`. Running `compinit` afterwards does not recover: `_comps[rg]` stays unset and TAB does not complete. The branch exists so that `ci/test-complete` can source the file without the completion system, but ordinary users reach it too. The FAQ should say the line must come after `compinit`. The script could also run `_rg` only for the test case (`_RG_COMPLETE_LIST_ARGS`) or a real autoload, and otherwise do nothing or print a clear message. This is not a regression, because sourcing also failed before this change.

## What I checked

I ran these in zsh 5.9, using scripts generated from the base and head `rg.zsh` with the encodings substituted by hand (`rg` was not built).

- **`fpath` autoload:** `rg --generate=complete-z<TAB>` completes on the first TAB.
- **`source` or `eval` after `compinit`:** registers `_comps[rg]=_rg`, including with `nounset` set. A real TAB completion works after `source`. At the base, `source` failed with `can only be called from completion function`.
- **`ci/test-complete`:** I did not run the script, which needs a built `rg`. I reproduced its argument-dump step, and base and head give identical output (341 lines).
- **Packaging:** the release workflow, the deb metadata and the brew formula all install the file as `_rg`, which the `funcstack` check matches.

## Minor notes, not counted as findings

- If someone saved the script in `fpath` under another name, such as `_ripgrep`, the first TAB now does nothing and the second one completes. At the base the first TAB worked. The repository's docs and packaging all use `_rg`, so I don't expect this to matter in practice.
- `FAQ.md:138` is missing a word: "easier to setup, is generally slower" should read "easier to set up, it is generally slower".
