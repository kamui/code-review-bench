# Code review: `main...review-head` (ripgrep #2957)

## Standards

No documented-standard violations and no baseline smells. Three judgement calls.

### 1. Prompt marker inside content meant for `.zshrc`: `FAQ.md:135`

*Judgement call, the most important on this axis.*

> add the following to your `$HOME/.zshrc` file:
> ```zsh
> $ source <(rg --generate complete-zsh)
> ```

`FAQ.md` uses `$ ` for commands typed at a prompt. The other `.zshrc` snippet in this diff (line 128, `fpath=(...)`) correctly omits it. This is an implicit convention, not a documented rule.

- **Why it matters:** A user who pastes the line as instructed gets `command not found: $` at every shell start, and the line loads no completions. Confirmed by running it.
- **Suggested fix:** Drop the `$ `, giving `source <(rg --generate complete-zsh)`.

### 2. Ungrammatical sentence: `FAQ.md:138-139`

*Judgement call, minor.*

> Note though that while this approach is easier to setup, is generally slower than the previous method, and will add more time to loading your shell prompt.

- **Why it matters:** The main clause has no subject, and "setup" should be the verb "set up". The second commit's stated purpose is to improve this text.
- **Suggested fix:** "Note that while this approach is easier to set up, it is generally slower than the previous method and will add time to loading your shell prompt."

### 3. Comment explains only half of the condition: `crates/core/flags/complete/rg.zsh:437-445`

*Judgement call, minor.*

> ```zsh
> # Don't run the completion function when being sourced by itself.
> ...
> if [[ $funcstack[1] == _rg ]] || (( ! $+functions[compdef] )); then
> ```

The `! $+functions[compdef]` branch does run `_rg` when the file is sourced by itself, which contradicts the comment as written.

- **Why it matters:** `ci/test-complete` depends on that branch: `get_comp_args` sources the file with `_RG_COMPLETE_LIST_ARGS=1` and no completion system loaded. `zsh.rs` says the script is maintained by hand and valued for its documentation. A later cleanup could remove the clause and break the CI check without realising why it was there.
- **Suggested fix:** Add a line such as "If `compdef` isn't available (e.g. when sourced by `ci/test-complete`), call the function directly so that it can dump its specs."

**Checked and conforming:** the new `rg.zsh` block follows the file's indentation and quoting conventions. The missing CHANGELOG entry is not a violation, because `RELEASE-CHECKLIST.md` handles the changelog at release time.

## Spec

Spec used: issue #2956 and the PR description. The core requirement is met when `compinit` has already run. Two findings, no scope creep.

### 1. The FAQ's `.zshrc` line fails when copied literally: `FAQ.md:135`

*Category (c), looks implemented but is wrong. Should fix.*

**Spec lines:** "Now, you can dynamically source completions in zsh by running `source <(rg --generate complete-zsh)`" and, from the issue, "The way I load many completions is by sourcing them in my `.zshrc`".

**Scenario (executed):** the FAQ says "add the following to your `$HOME/.zshrc` file", then shows `$ source <(rg --generate complete-zsh)` with a `$ ` prompt prefix. With that exact line in a `.zshrc` after `compinit`, every shell start printed `command not found: $`. With no other `_rg` on `fpath`, `rg` was not registered and `rg --generate=complete-zs<TAB>` did not complete.

- **Why it matters:** This is the only user-facing documentation of the new feature, and following it as written gives a startup error and does not load the completions. The neighbouring `.zshrc` snippet at line 128 has no `$`, so nothing hints that this one should be stripped.
- **Suggested fix:** Drop the `$ ` on line 135.

### 2. Sourcing before `compinit` still errors, and the FAQ doesn't mention the ordering: `crates/core/flags/complete/rg.zsh:441`, `FAQ.md:124-136`

*Category (c), lower severity.*

**Spec line:** "Before this commit, you would get an error after step 1. After this commit, it should work as expected."

**Scenario (executed):** when the script is sourced before `compinit`, or with no `compinit` at all, `compdef` is undefined, so the `(( ! $+functions[compdef] ))` test sends it to `_rg "$@"`. It prints `_rg:341: command not found: _arguments`, as the old script does in the same position. `rg` stays unregistered even after a later `compinit`, unless another `_rg` is on `fpath`.

**The recommended method has the same gap (executed):** with `fpath=($HOME/.zsh-complete $fpath)` placed after `compinit`, or with no `compinit`, there are no `rg` completions and no error.

**Context:** needing `compinit` first is normal for any script that calls `compdef`. The issue's own error shows the reporter had `compinit` loaded, so their case is fixed. The fallback branch is also deliberate, because `ci/test-complete` depends on it.

- **Why it matters:** The two methods need opposite orderings (`fpath` before `compinit`, `source` after it), and the FAQ mentions neither. The `_arguments` error does not point to the cause.
- **Suggested fix:** Documentation is enough: say that the `fpath` line goes before `autoload -Uz compinit && compinit`, and the `source` line goes after it. Optionally, the script could call `_rg` without `compdef` only when `_RG_COMPLETE_LIST_ARGS` is set, and otherwise print a clear message.

**Verified by execution** (zsh 5.8.1, with `rg --generate complete-zsh` emulated from the source):

| Setup | Result |
|---|---|
| PR test plan: `source` after `compinit`, new script | No error; `rg --generate=complete-zs<TAB>` completes to `complete-zsh` |
| Same setup, script from `main` | Reproduces the issue's `comparguments` error and does not register `rg` |
| `_rg` file in `fpath`, then `compinit` | First and later completions work |
| Sourced with `_RG_COMPLETE_LIST_ARGS=1` and no completion system, as `ci/test-complete` does | Output identical to `main` |

A built `rg` and the full `ci/test-complete` script were not run, because neither is available here.

## Summary

**Standards:** 3 findings, all judgement calls; worst is the `$ ` prompt marker in the `.zshrc` snippet (`FAQ.md:135`). **Spec:** 2 findings; worst is that the documented `.zshrc` line fails when copied literally (`FAQ.md:135`).
