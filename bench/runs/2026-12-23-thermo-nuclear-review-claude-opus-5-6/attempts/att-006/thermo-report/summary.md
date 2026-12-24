# Thermo nuclear review: BurntSushi/ripgrep#2957

Range reviewed: `79cbe89deb1151e703f4d91b19af9cdcc128b765..855bfa6cdae4f4fe8762f892fc4957635397083e` (`FAQ.md`, `crates/core/flags/complete/rg.zsh`).

The script change does what it sets out to do. I found no security issue and no regression for the `_rg` files that ripgrep's release, deb and brew packaging install. Both findings are in the new FAQ instructions, which do not work as written in some ordinary `.zshrc` setups.

## Findings

### 1. The `.zshrc` line for dynamic sourcing includes a `$ ` prompt, so copying it fails

Priority: Medium. `FAQ.md:131-136`.

The FAQ tells the reader to "add the following to your `$HOME/.zshrc` file", and the block contains `$ source <(rg --generate complete-zsh)`. The `$ ` prefix is a prompt marker in the FAQ's interactive examples, but this block is file content. The `fpath=...` block just above it, also meant for `.zshrc`, correctly has no prefix. I put the line verbatim in a `.zshrc` after `compinit` and started an interactive zsh 5.9. Startup printed `.zshrc:3: command not found: $`, `_comps[rg]` was empty, and `rg --generat<TAB>` completed nothing. With the `$ ` removed, the same file registered `_rg` and completed to `--generate=`. Anyone who copies the documented line gets an error in every new shell and no completions. Dropping the `$ ` fixes it.

### 2. Neither zsh method mentions `compinit`, and both fail if the line is on the wrong side of it

Priority: Low. `FAQ.md:124-136`.

The two methods need opposite placement relative to `compinit`, and the FAQ mentions neither the ordering nor `compinit` itself. The `fpath` line must come before `compinit`, because `compinit` scans `fpath` once when it runs. The `source` line must come after it, because the new check at `crates/core/flags/complete/rg.zsh:441` calls `_rg "$@"` immediately when `compdef` is not defined. I tested both placements in interactive zsh 5.9. With the `fpath` line after `compinit`, `_comps[rg]` stayed empty and `rg --generat<TAB>` did nothing, with no error. With the `source` line before `compinit`, or with no `compinit` at all, every shell start printed `_rg:341: command not found: _arguments` and `rg` had no completions. That is the same kind of source-time failure issue #2956 reported. Appending either line to `.zshrc` as instructed can therefore silently do nothing or add a startup error. The FAQ should say that `fpath` must be set before `compinit` runs and that `source` must come after it.

## What I checked

I ran the real script (with the encodings placeholder filled in and a stub `rg` on `PATH`) in scratch interactive zsh 5.9 shells. I did not build ripgrep or run `ci/test-complete`, since neither is available here.

- Autoloading from `fpath` as `_rg` completes on the first and second TAB, the same as the old script. `.github/workflows/release.yml`, `ci/build-and-publish-m2`, `Cargo.toml` and the brew formula all install the file as `_rg`.
- Sourcing after `compinit` works at top level, inside a function, through `eval`, and with `nounset` or `ksh_arrays` set.
- Sourcing with `_RG_COMPLETE_LIST_ARGS=1` and no `compdef`, as `ci/test-complete` does, gives byte-identical output for the old and new scripts.

Two observations I am not raising as findings:

- If someone saves the script in `fpath` under a name other than `_rg`, the first TAB in each shell now only registers the function, and completion works from the second TAB. Nothing in the repository installs it that way.
- `FAQ.md:138` is missing a word: "is generally slower" should be "it is generally slower".
