# Review: `main...review-head` (ripgrep PR #2957, "feat(completion): support sourcing zsh completion dynamically")

**Reviewed ref:** `review-head` = `855bfa6cdae4f4fe8762f892fc4957635397083e`. The checkout was clean (`git status --porcelain` empty) and HEAD matched the PR head. Merge-base is `79cbe89deb1151e703f4d91b19af9cdcc128b765` (= `main`). Diff: `FAQ.md` (+20/−3), `crates/core/flags/complete/rg.zsh` (+9/−1).

**Verdict:** Request changes. The two FAQ problems (items 1 and 2) are small, doc-only fixes. The `rg.zsh` change does what the PR says for the post-`compinit` case, and the autoload path is unaffected. Items 3–7 are optional or nits.

## Findings (most severe first)

### 1. Required — regression — `FAQ.md:135`
The zsh snippet under "add the following to your `$HOME/.zshrc` file" starts with a `$ ` prompt prefix, so it is not valid as written. Pasted into `.zshrc`, zsh runs a command named `$` and the `source` never happens, so the one-liner fails silently on every shell start. Remove the `$ ` prefix.

*Verified:* a `.zshrc` containing `$ source <(...)` gives `command not found: $` and the sourced code does not run. Without the prefix it runs.

### 2. Required — regression — `FAQ.md:128`
The FAQ does not say where the two new lines go relative to `compinit`. The `fpath=(...)` line must come before `compinit`. The `source <(rg --generate complete-zsh)` line must come after `compinit`. Sourced before `compinit`, the file calls `_rg` outside completion context and fails with `_rg:341: command not found: _arguments` (exit 1). State both ordering rules in the FAQ.

*Verified:* the pre-`compinit` source failure (head file, `zsh -f`). The fpath-after-`compinit` case was checked only in a worker's experiment, where the new fpath entry was not picked up after a single `compinit`.

### 3. Optional — pre-existing — `crates/core/flags/complete/rg.zsh:441`
Sourcing before `compinit` still errors. `main` has the same behaviour: its unconditional `_rg "$@"` also runs outside completion context. The new `|| (( ! $+functions[compdef] ))` clause routes that case into `_rg`, so this change does not fix it. Making the no-`compdef` case a no-op would break the `ci/test-complete` harness (see item 4), so it is not a free change. Document the ordering (item 2), or address it in a follow-up.

### 4. Optional — test coverage — `ci/test-complete:16`
No test covers the new `compdef _rg rg` branch. `ci/test-complete` runs `( _RG_COMPLETE_LIST_ARGS=1 source $1 )` in a fresh zsh. It passes only because `compdef` is absent, which sends it into `_rg` through the `|| (( ! $+functions[compdef] ))` clause. The harness output therefore depends implicitly on compinit being absent, and a regression in the `compdef` path would not be caught. Add a case that sources the file after `compinit` and checks that `_comps[rg]` is `_rg`. Alternatively, make the harness dependency explicit, for example by also testing `-n $_RG_COMPLETE_LIST_ARGS` in the condition.

*Not run here:* `ci/test-complete` needs a built `rg`, so this was established by reading the harness.

### 5. Nit — readability — `crates/core/flags/complete/rg.zsh:437`
The comment "Don't run the completion function when being sourced by itself" describes only the `$funcstack[1]` check. It does not explain the `compdef`-undefined clause, which exists for the `ci/test-complete` harness. Suggested comment: "Run `_rg` when autoloaded, or when `compdef` is unavailable (as in `ci/test-complete`, which sources this file to dump args). Otherwise register it."

### 6. Nit — prose — `FAQ.md:138`
"while this approach is easier to setup, is generally slower" is a broken sentence. Use "while this approach is easier to set up, it is generally slower". "will add more time to loading your shell prompt" should read "will add to shell startup time".

### 7. FYI — trade-off not stated — `FAQ.md:135`
`source <(rg ...)` runs whichever `rg` is first on `PATH` at every shell start and evaluates its output as shell code, so it also adds process-start and function-definition cost to each shell start. The fpath method runs `rg` once, at install. No vulnerability is introduced, since the trust is the same as running `rg` itself. The FAQ could say so for readers. The per-startup cost was not measured.

## Checked, no issue
- Autoload from `fpath`: `$funcstack[1]` is `_rg`, so the body runs and the `compdef` branch is not taken.
- Sourced after `compinit` (head file): exit 0 and `_comps[rg]=_rg`.
- Sourced at top level: `$funcstack[1]` is empty.
- `setopt nounset` with `compinit` then `source`: exit 0.
- The `[[ ... == _rg ]]` and `$+functions[compdef]` expressions are valid zsh.

## Verification performed
- Read-only git inspection of `main...review-head`. Clone left unchanged.
- Scratch zsh experiments (`zsh -f`, zsh 5.8.1) in `clone-work/review-scratch` and a worker scratch directory, using `rg.zsh` extracted from `review-head`:
  - no `compinit`, `source rg.zsh`: `_rg:341: command not found: _arguments`, exit 1;
  - `compinit -u`, then `source rg.zsh`: exit 0, `_comps[rg]=_rg`;
  - `$ source ...` in a zshrc: `command not found: $`;
  - `source ...` without `$ `: sourced code runs;
  - `main`'s `rg.zsh` after `compinit`: `_arguments:comparguments:325: can only be called from completion function`, exit 1 (the bug being fixed).
- One independent five-axis review by a fresh general-purpose worker (haiku, high), whose claims I checked against the experiments above.

## Limitations
- `cargo build`, `cargo test`, and `ci/test-complete` were unavailable (no vendored registry; `ci/test-complete` needs a built `rg`). The test suite was not run, so the PR's test evidence is the manual test plan only.
- The condition inversion (mutation) experiment was not performed. The task does not explicitly permit mutating a disposable copy of `rg.zsh`, and with no runnable test suite there is no test for a mutant to fail. The missing test (item 4) was established by reading the harness.

## Merge recommendation
**Request changes.** Required: items 1 and 2, FAQ fixes only. The `rg.zsh` logic change is sound for the stated goal. Items 3–7 are optional or cosmetic and do not block merge.
