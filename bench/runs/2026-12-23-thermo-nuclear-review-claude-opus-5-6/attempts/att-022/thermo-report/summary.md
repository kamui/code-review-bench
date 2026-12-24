# Thermo-nuclear review: BurntSushi/ripgrep#2957

Range reviewed: `79cbe89deb1151e703f4d91b19af9cdcc128b765..855bfa6cdae4f4fe8762f892fc4957635397083e` (`FAQ.md`, `crates/core/flags/complete/rg.zsh`).

The shell change does what it sets out to do once zsh's completion system is initialised. The two actionable findings are about the setup instructions the PR adds: followed as written, they leave the user without completions. There are no security issues or feature-gate leaks.

## Findings

### 1. The `.zshrc` line in the FAQ has a `$ ` prompt and fails when copied

**Priority: Medium.** `FAQ.md:135` (introduced at `FAQ.md:131-136`). The text says to "add the following to your `$HOME/.zshrc` file", but the line given is `$ source <(rg --generate complete-zsh)`. In a file, the leading `$` is not a prompt; zsh parses it as the command name. I put that exact line in a scratch `.zshrc` after `compinit` and started an interactive zsh 5.9. It printed `.zshrc:2: command not found: $`, `_rg` was not defined, and `$_comps[rg]` was empty. Anyone who copies the documented line gets an error at every shell start and no completions, so the feature this PR adds does not work from its own documentation. The `fpath=(...)` block just above, also meant for `.zshrc`, correctly has no prompt. Drop the `$ `.

### 2. Neither new zsh recipe says where it must go relative to `compinit`, and the wrong place fails

**Priority: Low.** `FAQ.md:124-136`, together with the guard at `crates/core/flags/complete/rg.zsh:441-442`. The two recipes have opposite ordering requirements and the FAQ mentions neither. The `source` recipe must run after `compinit`: the new guard calls `_rg "$@"` immediately when `compdef` is not defined, so sourcing earlier, or in a `.zshrc` that never runs `compinit`, runs the completion function outside completion. With zsh 5.9 this printed `_rg:341: command not found: _arguments`, returned 1, and left `rg` unregistered even when `compinit` ran afterwards. That is the same kind of startup failure as issue #2956. The `fpath` recipe must run before `compinit`: adding the directory afterwards left `$_comps[rg]` empty with no error, while adding it before registered `_rg`. A user who appends the `fpath` line to the end of an existing `.zshrc`, or puts the `source` line at the top, gets no completions. State the ordering for each recipe in the FAQ.

## What was checked

- **Autoload from `fpath` (packaged installs):** `$funcstack[1]` is `_rg` on first load, so completion runs on the first Tab. Behaviour matched the merge-base in a pseudo-terminal test, on both the first and second Tab.
- **Sourcing after `compinit`:** `source <(...)` and `eval "$(...)"` both return 0 and register `_rg`. Completing `--generate`, `--type` and `--encoding` values then works. The merge-base script reproduces the error from #2956.
- **`ci/test-complete`:** its way of sourcing the script, under the same shell options and without `compdef`, gives byte-identical output (341 lines) before and after the change. The script itself was not run because it needs a built `rg`.
- **Packaging and embedding:** the release workflow, the Debian and Homebrew packaging, and `ci/build-and-publish-m2` all install the file as `_rg`, which is the name the guard expects. The `!ENCODINGS!` substitution is unaffected.

Not raised as findings:

- If the file is installed under another name, such as `_ripgrep`, the first Tab only registers the function and completes nothing; later Tabs work. Before this change the first Tab worked too. Nothing in this repository installs it that way.
- Running `source _rg` with that bare name still hits the old error, because `$funcstack[1]` is then `_rg`. `source ./_rg` works, and the bare form failed before this change too.
- `FAQ.md:138` is missing a word: "is generally slower" should be "it is generally slower".

## Limits

The tests used scratch copies of the script with a stub `rg` and a two-entry encoding list, on zsh 5.9 only. The Rust crate was not built and its tests were not run.
