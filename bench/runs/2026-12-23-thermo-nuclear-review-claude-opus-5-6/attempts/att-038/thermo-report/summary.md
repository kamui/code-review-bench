# Review of BurntSushi/ripgrep#2957

Range: `79cbe89deb1151e703f4d91b19af9cdcc128b765..855bfa6cdae4f4fe8762f892fc4957635397083e`

The completion script change works. Both actionable findings are in the new FAQ instructions. I found no security issue, feature-gate leak or developer-workflow break.

## Findings

### 1. The `.zshrc` line for dynamic sourcing starts with a literal `$`, so copying it fails

**Priority: Medium.** `FAQ.md:135` (introduced at lines 131-136)

The new text tells readers to "add the following to your `$HOME/.zshrc` file", but the block contains `$ source <(rg --generate complete-zsh)`. The `$ ` is an interactive prompt marker, not zsh syntax. The other new `.zshrc` block, at line 128, correctly has no prompt marker, so nothing signals that this one must be edited first.

Evidence: I extracted line 135 verbatim into a scratch `.zshrc` after `compinit` and started an interactive zsh 5.9. It printed `.zshrc:2: command not found: $`, and `${_comps[rg]}` was empty. With only the `$ ` removed, the same file registered `_rg`, and `rg --generate=complete-zs<TAB>` completed.

Failure: anyone who follows the instruction as written gets an error on every shell start and no ripgrep completions. This is the feature the PR adds. Fix: drop the `$ ` from line 135.

### 2. Neither zsh recipe says where it must go relative to `compinit`, and both fail in the wrong position

**Priority: Low.** `FAQ.md:124-136`, with the related guard at `crates/core/flags/complete/rg.zsh:441-445`

The two methods need opposite placement. The `fpath` assignment must run before `compinit`, which scans `fpath` once. The `source` line must run after `compinit`, which is what defines `compdef`. The FAQ mentions neither `compinit` nor any ordering, and a plain `.zshrc` does not call `compinit` by itself.

Evidence, from scratch interactive shells on zsh 5.9:

- `source` line (without the `$ `) before `compinit`: `compdef` does not exist yet, so the guard's `(( ! $+functions[compdef] ))` arm runs `_rg "$@"` at top level. The shell prints `_rg:341: command not found: _arguments`, and `rg` is not registered even after `compinit` runs later.
- `fpath` line after `compinit`: no message, and `${_comps[rg]}` is empty.
- Each line in the correct position: `_rg` is registered and Tab completion works.

Failure: a reader who appends either snippet to an existing `.zshrc`, or has no `compinit` call, can end up without completions. The `source` case still fails with a confusing completion-internals error much like the one in #2956. The guard itself should stay, because `ci/test-complete` relies on running `_rg` when `compdef` is absent. Fix: state in the FAQ that `fpath` goes before `autoload -Uz compinit && compinit` and that `source` goes after it.

## What I checked

These checks used a stub `rg` that prints the head's `rg.zsh` with a short placeholder encoding list.

- **Autoload from `fpath`:** the first Tab press runs the `$funcstack[1] == _rg` arm and completes correctly, so existing packaged installs of `_rg` keep working.
- **Sourcing after `compinit`:** the script registers `_rg` for `rg` and completes correctly.
- **Shell options:** both loading methods still completed with `extendedglob`, `nounset`, `kshautoload`, `shwordsplit` and `ksharrays` set. With `ksharrays`, sourcing also printed one `bad output format specification` error but still registered. That option is rare in interactive shells, so I am not raising it as a finding.
- **`ci/test-complete`:** I reproduced its option setup and its `source` call. The base and head scripts each emitted the same 341 lines, so its option extraction is unaffected.
- **Packaging:** the release workflow, `ci/build-and-publish-m2` and the Homebrew formula all still ship the script as `_rg`, the name the guard expects.

Not run: `cargo build`, `cargo test` and the real `ci/test-complete`, which are unavailable here. All runtime checks used zsh 5.9 only.
