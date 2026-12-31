Review of `main...review-head` (commits `7c2a7b0`, `855bfa6`; `FAQ.md` and `crates/core/flags/complete/rg.zsh`). Spec source: issue #2956 and the PR body. The repo has no `CONTRIBUTING.md` or `CODING_STANDARDS.md`, so the Standards axis used the conventions in `rg.zsh`, `ci/test-complete` and `FAQ.md`, plus the smell baseline.

## Standards

**1. `FAQ.md:135`: the `.zshrc` snippet includes a `$ ` prompt (hard violation of the FAQ's shell-snippet convention, which is observed in the document rather than written down)**

```zsh
$ source <(rg --generate complete-zsh)
```

- **Convention:** in this FAQ, `$ ` marks a command typed at the prompt, and file contents are shown without it. The `fpath=(...)` block just above (line 128), also meant for `.zshrc`, follows this.
- **Why it matters:** the text says to "add the following to your `$HOME/.zshrc` file". Anyone who copies the line as written gets `command not found: $` when the shell starts (checked with `zsh -f`).
- **Fix:** remove the `$ `.

**2. `crates/core/flags/complete/rg.zsh:437-445`: the comment doesn't match what the code does (judgement call)**

```zsh
# Don't run the completion function when being sourced by itself.
...
if [[ $funcstack[1] == _rg ]] || (( ! $+functions[compdef] )); then
  _rg "$@"
```

- **Mismatch:** if the file is sourced before `compinit` has run, `compdef` doesn't exist, so `_rg` does run. In a clean interactive zsh this printed `_rg:341: command not found: _arguments` and returned status 1.
- **Unexplained clause:** the `! $+functions[compdef]` branch is also what lets `ci/test-complete` source the file and get the argument list. The comment doesn't say so, so someone could easily "fix" the condition and break that check.
- **Fix:** have the comment explain all three cases: autoloaded as `_rg`, sourced after `compinit`, and no `compdef` (the CI script). For users without `compinit`, either handle that case separately while keeping the `_RG_COMPLETE_LIST_ARGS` path working, or say in `FAQ.md` that the `source` line must come after `compinit`. The FAQ currently doesn't mention this.

**3. `FAQ.md:138-139`: broken sentence (judgement call)**

"Note though that while this approach is easier to setup, is generally slower than the previous method"

- **Why it matters:** the sentence is missing its subject, and "setup" should be the verb "set up".
- **Fix:** "Note, though, that while this approach is easier to set up, it is generally slower than the previous method and adds to your shell's startup time."

No baseline smells were found.

## Spec

Nothing the spec asked for is missing, and there is no material scope creep. The `completions` typo fix, the `fpath` instructions and the speed caveat go slightly beyond the issue, but they document this feature or sit next to it. The main requirement of #2956 works when `compinit` has already run. All three findings are cases of "implemented, but wrong".

**1. `FAQ.md:135`: the snippet for `.zshrc` fails if copied as written (medium)**

- **Spec:** "Now, you can dynamically source completions in zsh by running `$ source <(rg --generate complete-zsh)`"
- **Problem:** the FAQ says to "add the following to your `$HOME/.zshrc` file", but the block starts with the `$ ` prompt.
- **Verified:** an rc file holding a `$ source <(…)` line gives `.zshrc:1: command not found: $`, and nothing is sourced.
- **Fix:** remove the `$ `.

**2. `crates/core/flags/complete/rg.zsh:441-442` and `FAQ.md:132-136`: sourcing before `compinit` still errors (medium)**

- **Spec:** "Before this commit, you would get an error after step 1. After this commit, it should work as expected."
- **Problem:** when `compdef` isn't defined, the script falls into `_rg "$@"` and runs the completion function at shell startup.
- **Verified:** under `zsh -f`, this prints `_rg:341: command not found: _arguments` with status 1, the same as `main`. Running `compinit` afterwards doesn't register the sourced `_rg`.
- **Docs gap:** the FAQ never says the `source` line must come after `compinit`. The `fpath=` line at 128 likewise has to come before it, and the FAQ doesn't say that either.
- **Fix:** document the ordering, and don't call `_rg` just because `compdef` is missing (see the snippet under finding 3).

**3. `crates/core/flags/complete/rg.zsh:441-445`: an `fpath` install under a filename other than `_rg` loses the first TAB (low)**

- **Spec:** existing `fpath`/`compinit` installs must keep working. The PR body describes that route as "save the completion script to a file".
- **Problem:** the check `$funcstack[1] == _rg` assumes the file is named `_rg`. With a file such as `_ripgrep` (which still has `#compdef rg`), the first TAB only runs `compdef _rg rg` and completes nothing. Later TABs work.
- **Verified:** reproduced with a real TAB in `zpty`. `main` completes on the first TAB.
- **Impact:** the documented name, `_rg`, is unaffected, as are the release archives, which use it.

Suggested fix for findings 2 and 3:

```zsh
if (( ${+compstate} )) || [[ -n ${_RG_COMPLETE_LIST_ARGS-} ]]; then
  _rg "$@"
elif (( $+functions[compdef] )); then
  compdef _rg rg
fi
```

`compstate` exists only during completion. Tested on a scratch copy:

- TAB completes twice in a row when sourced, installed as `_rg`, and installed as `_ripgrep`.
- Sourcing without `compinit` is silent with status 0.
- The `_RG_COMPLETE_LIST_ARGS=1` path still prints the argument list.

## Summary

- **Standards:** 3 findings. The worst is the `$ ` prompt in the `.zshrc` snippet (`FAQ.md:135`).
- **Spec:** 3 findings. The worst is the same `.zshrc` snippet failing when copied (`FAQ.md:135`).

**Limits:** `rg` was not built and `ci/test-complete` was not run; its sourcing behaviour was only simulated. The shell checks used `rg.zsh` with a placeholder in place of `!ENCODINGS!`, on zsh 5.8.1. The FAQ's claim that sourcing is slower was not checked.
