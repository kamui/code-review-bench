# Thermo nuclear review: ripgrep #2957 (`79cbe89..855bfa6`)

I found no security problems and no high or medium priority bugs. There are two low-priority problems, both about following the new zsh instructions.

## Findings

### P3: Neither documented zsh method states its `compinit` ordering requirement

**Location:** `FAQ.md:124-136`, `crates/core/flags/complete/rg.zsh:441-445`

The two methods have opposite ordering requirements, and the FAQ gives neither.

- **`source <(...)` must come after `compinit`.** If `compdef` is not yet defined, `(( ! $+functions[compdef] ))` is true and the script calls `_rg "$@"` at load time, outside any completion context. In `zsh -f`, sourcing the generated script printed `_rg:341: command not found: _arguments` and returned 1. Running `compinit` afterwards left `_comps[rg]` unset.
- **The `fpath=(...)` line must come before `compinit`.** With `fpath` extended after `compinit`, `_comps[rg]` stayed unset and nothing was printed. With the same line before `compinit`, it was `_rg`.

**Impact:** a user whose `.zshrc` has no earlier `compinit` call, and who adds the `source` line, gets an error at every shell start and no `rg` completion. That is the kind of failure #2956 reported. A user who appends the `fpath` line below their existing `compinit` (or framework initialisation) silently gets no completion.

The `source` failure also happened before this change. It is reported here because the branch now documents that method as supported. Saying "after `compinit`" for `source`, and "before `compinit`" for `fpath`, would close the gap.

### P3: The `.zshrc` snippet includes a `$ ` prompt, so copying it fails

**Location:** `FAQ.md:131-136`

The text says to "add the following to your `$HOME/.zshrc` file", but the block reads `$ source <(rg --generate complete-zsh)`. The `.zshrc` block just above it (`FAQ.md:127-129`) correctly has no prompt.

I put a line of this form in a file and sourced it. zsh reported `command not found: $` with status 127.

**Impact:** anyone who copies the line as instructed gets that error at every shell start, and completion is never loaded. The fix is to drop the leading `$ `.

## What I checked

I ran zsh 5.9 on scratch copies of the script with `!ENCODINGS!` substituted, as `zsh.rs` does.

- **Sourced or `eval`'d after `compinit`:** `rg` is registered to `_rg` with no error.
- **Real TAB completion (pseudo-terminal):** `rg --generate=complete-zs<TAB>` completed on the first TAB, both autoloaded from `fpath` as `_rg` and sourced after `compinit`.
- **`ci/test-complete`:** I did not run the script, which needs a built `rg`. Its `get_comp_args` step, run on its own, returned 341 specs for both base and head in a normal environment.
- **Packaging:** the Debian asset, the Homebrew formula and the release workflows all install the file as `_rg`, which the new `$funcstack[1] == _rg` test depends on.
- **Security and feature gates:** the branch adds no new input handling, and I saw no feature gating involved.

## Minor observations (not counted as findings)

These are real behaviour changes, but each needs an unusual setup.

- **`compinit` in `.zshenv`:** `ci/test-complete` sources `rg.zsh` to list its option specs. If a developer's `.zshenv` runs `compinit`, `compdef` exists, so the script now registers instead of listing. `get_comp_args` then returned 0 specs on head and 341 on base, so the check would fail with `Failed to get comp_args`.
- **Renamed completion file:** if the file is installed in `fpath` under another name, such as `_ripgrep`, the first TAB only registers `_rg` and completes nothing. A second TAB works. No install path in this repository renames it.

## Not run

`cargo build`, `cargo test` and the full `ci/test-complete` were unavailable.
