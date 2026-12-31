Review of `main...review-head` (79cbe89..855bfa6, commits 7c2a7b0 and 855bfa6).

## Standards

No hard violations of a documented standard and no baseline smells were found. All six items are judgement calls.

1. **`FAQ.md:135`: shell prompt inside `.zshrc` content** (judgement call)
   - The text says to add this to `.zshrc`, but the line is `$ source <(rg --generate complete-zsh)`.
   - Elsewhere in the FAQ, `$ ` marks a command typed at a prompt. The `.zshrc` line at line 128 correctly has no prefix.
   - Pasted literally, it tries to run a command named `$`.
   - **Fix:** drop the `$ `.

2. **`FAQ.md:124-136`: `compinit` ordering is not mentioned** (judgement call; an accuracy problem more than a standards one)
   - `source <(…)` only works after `compinit`. In a scratch `zsh -f` run, sourcing before it fails with `_rg:341: command not found: _arguments`; sourcing after it registers `_rg`.
   - The `fpath=` line at line 128 also has to come before `compinit`.
   - **Fix:** state both orderings.

3. **`FAQ.md:138-139`: broken sentence** (judgement call)
   - "while this approach is easier to setup, is generally slower" is missing its subject, and the verb form is "set up".
   - **Fix:** "Note, though, that while this approach is easier to set up, it is generally slower…"

4. **`CHANGELOG.md`, `TBD` section (line 1): no entry for the new feature** (judgement call)
   - Sourcing the zsh completion is a user-visible feature that closes #2956.
   - `RELEASE-CHECKLIST.md` only says to "Update the CHANGELOG as appropriate" at release time, so this is not a breach. Some earlier changes did add their entry in the same commit, such as e0a8567 for fish completions.
   - **Fix:** add a line under `TBD`.

5. **`crates/core/flags/complete/rg.zsh:437-445`: comment doesn't explain the condition** (judgement call)
   - "Don't run the completion function when being sourced by itself" is unclear.
   - It also doesn't say why `_rg` still runs when `compdef` is missing. Under `zsh -f`, that branch is what lets `ci/test-complete` get the argument specs. For a user who sources the script before `compinit`, it produces the `compinit` ordering error above.
   - **Fix:** describe the three cases: autoloaded from `fpath`, sourced after `compinit`, and no `compdef`.

6. **`crates/core/flags/complete/rg.zsh:441`: `ci/test-complete` now depends on the shell environment** (judgement call; minor, edge case)
   - The script header asks developers to run `ci/test-complete`, which sources this file with `_RG_COMPLETE_LIST_ARGS=1`.
   - If `compdef` is already defined in that shell (for example, `compinit` run from `.zshenv`), the file now registers the completion instead of listing the specs.
   - A scratch reproduction of that sourcing step gave 341 lines without `compdef` and 0 with it. With 0 lines, the script would report `Failed to get comp_args`. `ci/test-complete` itself was not run.
   - **Fix:** also call `_rg` when `_RG_COMPLETE_LIST_ARGS` is set, or have the test run with `zsh -f`.

## Spec

Spec source: issue #2956 and the PR body. The core requirement is met once `compinit` has run: both `source <(rg --generate complete-zsh)` and `eval "$(…)"` register the completion, and `rg --generate=complete-zs<TAB>` completes both when sourced and when installed as `_rg` on `fpath`. There is no scope creep of substance; the extra FAQ text documents the feature.

1. **Missing or partial: sourcing before `compinit` still fails** (medium), `crates/core/flags/complete/rg.zsh:441-445`, `FAQ.md:131-136`

   > Spec: "The way I load many completions is by sourcing them in my `.zshrc`"; "After this commit, it should work as expected."

   - **Problem:** if `compdef` is not defined, the `|| (( ! $+functions[compdef] ))` branch runs `_rg` outside completion context. A `.zshrc` that sources it before `compinit` prints `_rg:341: command not found: _arguments` with status 1.
   - **No later recovery:** running `compinit` afterwards does not register the completion from the sourced script.
   - **Docs:** the FAQ never says the `source` line must come after `compinit`. The user gets an error much like the reported one, with no hint why.
   - **Fix:** say in the FAQ that it must follow `autoload -Uz compinit && compinit`. In the script, run `_rg` only when autoloaded or when `_RG_COMPLETE_LIST_ARGS` is set, which `ci/test-complete` relies on. Otherwise call `compdef`, or print a clear message:

     ```zsh
     if [[ $zsh_eval_context[-1] == loadautofunc || -n $_RG_COMPLETE_LIST_ARGS ]]; then
       _rg "$@"
     elif (( $+functions[compdef] )); then
       compdef _rg rg
     else
       print -ru2 -- 'rg completions: run compinit before sourcing this script'
     fi
     ```

     A scratch copy of this completed on the first Tab when installed on `fpath` (as `_rg` or another name) and when sourced after `compinit`. Sourcing with `_RG_COMPLETE_LIST_ARGS=1` still printed the specs. Neither `ci/test-complete` nor the no-`compinit` message branch was run.

2. **Implemented but wrong: the FAQ's `.zshrc` snippet includes a shell prompt** (medium), `FAQ.md:135`

   > Spec: "Now, you can dynamically source completions in zsh by running `source <(rg --generate complete-zsh)`"

   - **Problem:** the text says to "add the following to your `$HOME/.zshrc` file", but the line is `$ source <(rg --generate complete-zsh)`. Pasted as written, zsh reports `command not found: $` (checked with a `$ source /dev/null` script) and no completion is loaded.
   - **Fix:** remove the `$ `.
   - **Same passage (nit), `FAQ.md:138`:** "is easier to setup, is generally slower" should read "is easier to set up, it is generally slower".

3. **Implemented but wrong: first Tab fails if the `fpath` file is not named `_rg`** (low), `crates/core/flags/complete/rg.zsh:441`

   > Review brief (not the issue or PR text): the existing fpath/autoload installation path "must keep working".

   - **Problem:** `#compdef rg` lets the file have any `_name`, but the new check hardcodes `_rg`. Installed as `_ripgrep`, the first Tab only re-registers the completion and beeps; the second Tab completes. On `main`, the first Tab completes.
   - **Scope:** the FAQ, release workflow and packaging references checked all use `_rg`, so this only affects custom installs.
   - **Fix:** the `zsh_eval_context` check in the first Spec finding covers it.

---

**Summary:** Standards: 6 findings (0 hard violations); the worst is the `$ ` prompt in the `.zshrc` snippet (`FAQ.md:135`). Spec: 3 findings; the worst is that sourcing before `compinit` still fails (`rg.zsh:441-445`). The two axes overlap on the prompt, the broken sentence and the `compinit` ordering.

Checks were run with zsh 5.8.1 scratch scripts and a stub `rg` that prints `rg.zsh` with `!ENCODINGS!` substituted. `cargo build`, `cargo test` and `ci/test-complete` were not run.
