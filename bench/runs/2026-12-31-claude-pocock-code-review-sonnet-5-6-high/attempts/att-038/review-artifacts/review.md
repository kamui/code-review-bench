## Standards

No hard violations of a documented standard. The four items below are judgement calls or plain errors in the prose. No Fowler smells worth reporting.

**S1. `FAQ.md:132-135`: a `$ ` prompt on a line meant for `.zshrc`** (judgement call on the convention; the breakage is a plain error)

The text says to "add the following to your `$HOME/.zshrc` file", then shows `$ source <(rg --generate complete-zsh)`. Elsewhere the FAQ uses `$ ` for commands typed at a prompt. The `.zshrc` snippet just above, at line 128, correctly has none.

- **Why it matters:** Pasting the line into `.zshrc` fails with `command not found: $` (confirmed with zsh 5.8.1).
- **Fix:** Remove the `$ `.

**S2. `FAQ.md:138-139`: grammar in the new note** (plain error)

"Note though that while this approach is easier to setup, is generally slower than the previous method…" is missing a subject, and "setup" is the noun form.

- **Fix:** "…easier to set up, it is generally slower…"

**S3. `FAQ.md:118, 127, 134`: fence style differs from the neighbouring blocks** (judgement call, minor)

The zsh blocks are tagged ` ```zsh `, while the bash, fish and PowerShell command blocks in the same answer use bare ` ``` `. The FAQ tags a few blocks elsewhere (`powershell`), so there is no strict rule.

- **Why it matters:** One list of parallel per-shell instructions now renders inconsistently.
- **Fix:** Use bare fences, or tag all the sibling blocks.

**S4. `crates/core/flags/complete/rg.zsh:437-441`: the comment doesn't match the condition** (judgement call; no documented rule covers it)

The comment says "Don't run the completion function when being sourced by itself", but `(( ! $+functions[compdef] ))` deliberately runs it when the file is sourced without `compdef`. Nothing says why that branch exists. From reading `ci/test-complete`, it is what keeps the check working: it sources this file, without `compinit`, with `_RG_COMPLETE_LIST_ARGS=1`. The issue and PR links don't explain either condition.

- **Why it matters:** Someone tidying the condition could remove the second test and break `ci/test-complete`, which the file header tells contributors to run. That script was not run because it needs a built `rg`.
- **Fix:** Explain both cases in the comment: `funcstack[1] == _rg` means zsh autoloaded it as the completion function; no `compdef` means it was sourced without the completion system, as `ci/test-complete` does.

## Spec

The core requirement of #2956 is met. The remaining problems are in the FAQ instructions and unstated preconditions.

Tested with zsh 5.8.1, using `rg.zsh` with `!ENCODINGS!` substituted as `zsh.rs` does and a stub `rg` that prints it (the crate was not built). The before-`compinit`, `fpath`-autoload and Tab tests excluded the system's own vendor `_rg`.

- `source <(rg --generate complete-zsh)` after `compinit` exits 0 and registers `_comps[rg]=_rg`. Tab on `rg --generate=complete-zs` completes to `complete-zsh`, so both steps of the PR test plan pass.
- `eval "$(rg --generate complete-zsh)"` after `compinit` also registers it.
- Installing as `_rg` on `fpath` (the packaged and release-archive layout) still works, including Tab completion.

**A1. `crates/core/flags/complete/rg.zsh:441-445`, `FAQ.md:131-139`: sourcing before `compinit` still fails, and nothing says it must come after** (missing or partial; low–medium)

> "The way I load many completions is by sourcing them in my `.zshrc`"

When `compdef` is undefined, the `! $+functions[compdef]` branch runs `_rg "$@"` at source time. Verified: in `zsh -f`, running `source <(rg --generate complete-zsh)` and then `compinit` makes the source step print `_rg:341: command not found: _arguments` and return 1. `_comps[rg]` stays unset and Tab does not complete.

- **Why it matters:** A `.zshrc` with the source line above `compinit` gets an obscure error and no completion. This is not a regression, and needing `compinit` first is reasonable, but users aren't told.
- **Fix:** Say in the FAQ that the line must come after `autoload -Uz compinit && compinit`. Optionally, have the script print a clear message or do nothing in this case. `ci/test-complete` relies on the current `_rg` call, so keep that path when `_RG_COMPLETE_LIST_ARGS` is set.

**C1. `FAQ.md:135`: the FAQ's `.zshrc` line includes a shell prompt** (implemented but wrong; medium)

> "Now, you can dynamically source completions in zsh by running `source <(rg --generate complete-zsh)`"

The FAQ says "add the following to your `$HOME/.zshrc` file", then shows `$ source <(rg --generate complete-zsh)`. Verified: running that line as written gives `command not found: $` (status 127), and no completion is loaded.

- **Why it matters:** Anyone copying the block into `.zshrc`, as instructed, gets an error on every shell start.
- **Fix:** Remove the `$ `, as the `fpath=` block just above already does.

**C2. `FAQ.md:124-129`: the recommended `fpath` steps don't mention ordering** (implemented but wrong; low)

> "`rg --generate=complete-zsh > /somewhere/in/fpath/_rg` and it works"

The FAQ says to add the directory to `fpath` in `.zshrc`, but not that this must happen before `compinit`. Checked while assembling this report: adding the directory after `compinit` leaves `_comps[rg]` unset.

- **Why it matters:** `compinit` only scans the `fpath` that exists when it runs. A user who appends the line at the end of `.zshrc`, after `compinit` or a framework that calls it, gets no `rg` completion.
- **Fix:** Add "before `compinit` is called".

**C3. `crates/core/flags/complete/rg.zsh:441-445`: `ci/test-complete` can now get no options** (implemented but wrong; low, developer-only)

> "Run ci/test-complete after building to ensure that the options supported by this function stay in synch with the `rg` binary."

The test lists options by sourcing `rg.zsh`. If `compdef` already exists, for example because `~/.zshenv` runs `compinit`, sourcing now registers the completion instead of calling `_rg`. Verified by sourcing directly (the full CI script was not run): with `_RG_COMPLETE_LIST_ARGS=1`, sourcing prints 341 lines without `compdef` and 0 lines with it. The test would then report "Failed to get comp_args".

- **Why it matters:** Only unusual developer setups are affected. A clean CI shell should be fine.
- **Fix:** Add `|| (( $+_RG_COMPLETE_LIST_ARGS ))` to the first condition.

No scope creep found: the FAQ additions document the new feature, and the "completes" → "completions" fix is trivial.

**Summary:** Standards has 4 findings (no hard violations), the worst being the `$ ` prompt that breaks the `.zshrc` snippet (S1); Spec has 4 findings, the worst being that same broken snippet, rated medium (C1).
