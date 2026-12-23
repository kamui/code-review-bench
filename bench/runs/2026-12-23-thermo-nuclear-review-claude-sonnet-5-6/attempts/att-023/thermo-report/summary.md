# Thermo-nuclear review: ripgrep#2957, `79cbe89..855bfa6`

The change to `rg.zsh` does what it sets out to do. I found no security problem, feature-gate leak or build/CI breakage in it. There are two low-priority problems, both in the new zsh instructions in `FAQ.md`.

## Findings

### 1. [P3, Low] The `.zshrc` snippet for `source` includes a `$ ` prompt

`FAQ.md:132-136`. The text says to "add the following to your `$HOME/.zshrc` file", but the block to be added is `$ source <(rg --generate complete-zsh)`, with a leading shell prompt. The `fpath` snippet just above it (`FAQ.md:127-129`), which is also meant for `.zshrc`, has no prompt.

Evidence: I put the line exactly as written into a scratch `.zshrc`, after `compinit`. Shell startup printed `.zshrc:2: command not found: $`, and `_comps[rg]` stayed unset.

Impact: anyone who copies the block into `.zshrc`, as instructed, gets an error on every shell start and no `rg` completion. The fix is to drop the `$ `.

### 2. [P3, Low] The zsh instructions do not say where the lines go relative to `compinit`

`FAQ.md:124-136`. The two methods have opposite ordering requirements, and neither is stated:

- The `fpath=(...)` line must come **before** `compinit`. `compinit` scans `fpath` when it runs.
- The `source <(...)` line must come **after** `compinit`. The new guard at `crates/core/flags/complete/rg.zsh:441` only calls `compdef` if that function already exists. Otherwise it runs `_rg` directly.

Evidence, from clean interactive zsh 5.9 shells:

| `.zshrc` order | Result |
| --- | --- |
| `source` after `compinit` | `_comps[rg]=_rg` |
| `source` before `compinit` | `_rg:341: command not found: _arguments`; `rg` not registered |
| `source` with no `compinit` | same error |
| `fpath` line before `compinit` | `_comps[rg]=_rg` |
| `fpath` line after `compinit` | no message; `rg` not registered |

Impact: appending a line to the end of `.zshrc` usually puts it after `compinit`, so the recommended `fpath` method then fails silently. A `source` line placed above `compinit` prints an error on every shell start. The `source` error also happens at the merge-base, so the code change did not introduce it. What is new is that the FAQ now tells users to add these lines without saying where. One sentence covering both orderings, and the need for `compinit`, would fix it.

## What I checked in the code change

- **Sourcing after `compinit` (the fix for #2956).** At the merge-base it fails with `_arguments:comparguments:327: can only be called from completion function`. At head it registers `_rg`, and TAB on `rg --generate=complete-z` completes to `complete-zsh`. `eval "$(rg --generate=complete-zsh)"` also registers.
- **Autoload from `fpath` as `_rg`.** `funcstack[1]` is `_rg`, and completion works on the first TAB. The release, deb and brew packaging in the repository all use this file name.
- **`ci/test-complete`.** I did not run the script, because it needs a built `rg`. I reproduced its sourcing step with the same `emulate` options. The merge-base and head scripts produced identical output (341 spec lines, status 0).
- **Below the reporting bar.** If the file is installed in `fpath` under another name, such as `_ripgrep`, the first TAB now only registers `_rg` and completes nothing. The second TAB works. No packaging or documentation in the repository uses another name, so I have not counted this as a finding.

## Limits

`cargo build` and `cargo test` were not available. The script under test was generated outside the clone by substituting `encodings.sh` for `!ENCODINGS!`, as `zsh.rs` does. `rg` was a stand-in that only prints that file. The clone was not modified.
