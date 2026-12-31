# Review: feat(completion): support sourcing zsh completion dynamically (#2957)

**Verdict: Request changes.** The zsh code does what the PR claims. The problems are in the new FAQ instructions: the `source` line fails if copied as written, and both methods depend on an ordering the text doesn't mention. Both fixes are small text edits.

Reviewed ref: `review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e`, against merge-base `79cbe89deb1151e703f4d91b19af9cdcc128b765`. The checkout was clean before and after the review.

## Required changes

### 1

`FAQ.md:135`: **The `source` line includes a `$ ` prompt, so it fails when pasted into `.zshrc`.** The text tells readers to add this line to `$HOME/.zshrc`, but the snippet is `$ source <(rg --generate complete-zsh)`. With that exact line in a scratch `.zshrc`, every shell start printed `.zshrc:3: command not found: $` and no `rg` completion was registered. Without the `$ `, the same file registered `_rg`. The `fpath=` snippet just above correctly has no prompt.

**Why it matters:** This is the documented way to use the feature this PR adds, and it does not work as written.

**Suggested fix:** Change the line to `source <(rg --generate complete-zsh)`.

### 2

`FAQ.md:124-136`: **Neither zsh method says where the line must go relative to `compinit`, and both fail in the wrong place.** I tested each order in a scratch `.zshrc`:

| Line | Before `compinit` | After `compinit` |
| --- | --- | --- |
| `fpath=(...)` | works | no completion, no error |
| `source <(rg ...)` | `_rg:341: command not found: _arguments`, no completion | works |

The two methods need opposite placement, so a reader cannot infer one from the other. The `source` failure comes from the `! $+functions[compdef]` fallback at `rg.zsh:441`, which runs `_rg` when `compdef` does not exist yet.

**Why it matters:** Adding the `fpath` line at the end of an existing `.zshrc`, a natural place to put it, silently does nothing. The missing `fpath` step was a gap in the old FAQ; these new instructions only partly close it.

**Suggested fix:** Say that the `fpath` line must come before `compinit` is called, and the `source` line after it.

## Optional and informational

### 3

**Optional:** `crates/core/flags/complete/rg.zsh:441-445`: **No test covers the new behavior.** `ci/test-complete` never loads `compdef`, so it only reaches the fallback that runs `_rg`. I ran its option-extraction step on scratch copies of the script. Output was identical to the original after changing `== _rg` to `!= _rg`, and also after replacing `compdef _rg rg` with a no-op. The first change brings back the error from #2956; the second removes the feature.

**Why it matters:** A later edit could break sourcing again while CI stays green.

**Suggested fix:** Add a sourcing case to `ci/test-complete`. This check passed on the head script and failed on the base script and on both changes above:

```zsh
zsh -f -c '
  autoload -Uz compinit && compinit -D -u
  unset "_comps[rg]"
  source $1 && [[ ${_comps[rg]-} == _rg ]]
' zsh $_rg
```

### 4

**Nit:** `FAQ.md:138-139`: The sentence is missing its subject ("while this approach is easier to setup, is generally slower"), and the verb should be "set up".

**Suggested fix:** "Note though that while this approach is easier to set up, it is generally slower than the previous method and will add more time to loading your shell prompt."

### 5

**FYI:** `crates/core/flags/complete/rg.zsh:441`: The check depends on the autoloaded file being named `_rg`. When I installed the script as `_ripgrep`, the first Tab in each shell completed nothing and the second worked; on the base, the first Tab worked too. The release archives, Debian package, Homebrew formula and FAQ all use `_rg`, so only people who renamed the file are affected. No action needed.

## Five axes

- **Correctness:** The script change works. Sourcing after `compinit` failed on the base with the error from #2956; on the head it registers `_rg`, and `rg --generate=complete-zs<TAB>` completes. Autoloading from `fpath` as `_rg` still completes on the first Tab. The FAQ problems are findings 1 and 2.
- **Readability:** The condition is short and has a comment linking to the issue and PR.
- **Architecture:** One script still serves autoloading, sourcing and `ci/test-complete`. The change is small and focused, with no new dependencies.
- **Security:** No concerns. The `source` method runs the output of the user's own `rg` binary.
- **Performance:** The added check is negligible. The FAQ already says that sourcing slows shell startup.

## Verification

- **Run:** scratch copies of the base and head scripts under zsh 5.8.1, outside the clone, with a placeholder encoding list and a stub `rg` that prints the script. I excluded the host's own installed `_rg` so it could not affect results.
- **Condition inversion:** done on scratch copies, using only the option-extraction step of `ci/test-complete`. The step that compares options with `rg --help` needs a built `rg`.
- **Not run:** `cargo build`, `cargo test` and the full `ci/test-complete`, which were unavailable here. I have no CI results for this commit.

## Pre-existing problems

No separate findings. The old FAQ never mentioned `fpath`, as noted in finding 2.

## Recommendation

**Request changes.** Fix findings 1 and 2 before merging. The test in finding 3 is worth adding but should not block the merge.
