# Code review: `main...review-head` (BurntSushi/ripgrep#2957)

Fixed point: `main` (79cbe89). Commits: `7c2a7b0` feat(completion): support sourcing zsh completion dynamically; `855bfa6` improve FAQ text for zsh completions. Diff: `FAQ.md`, `crates/core/flags/complete/rg.zsh`. Spec: originating issue #2956 and the PR body. No repo standards documents (no CONTRIBUTING, CODING_STANDARDS, AGENTS or CLAUDE file at the merge-base), so Standards ran against the smell baseline and the conventions visible in the changed files.

## Standards

**(a) Documented-standard breaches:** No breach of the repo's documented conventions found. The only in-scope sources are the conventions visible in the changed files.
- FAQ.md mixes bare and language-tagged fences (`powershell`, and now `zsh`), so the new `zsh` fences fit.
- No added line exceeds 80 columns, matching the wrapped prose around it.
- The new rg.zsh conditional uses the file's existing `[[ ]]` / `(( ))` / `# ` comment style.
- The `ci/test-complete` note in rg.zsh's header and the CHANGELOG "Unreleased" section were not applied (tooling, and not a convention visible in these files).

One finding is a hard defect against the section's own convention, and the rest are judgement calls:

1. **FAQ.md:135**, severity **important**. The line `$ source <(rg --generate complete-zsh)` sits in a block that the text says goes into `$HOME/.zshrc`, but it carries a terminal `$ ` prompt. The fpath block for the same file (FAQ.md:127-129) has no prompt. A user who pastes the line into `.zshrc` gets a "command not found" error on every shell start, and the dynamic completion never loads. This is a hard inconsistency with the section's own `$`-prompt-for-terminal, bare-for-file pattern.
2. **FAQ.md:138-139**, severity **nit**. "while this approach is easier to setup, is generally slower" has a misplaced comma, and "setup" should be "set up" as a verb. No functional impact.
3. **rg.zsh:437-441**, severity **nit**. The comment (437-440) explains only the `$funcstack[1] == _rg` disjunct. The `(( ! $+functions[compdef] ))` branch on line 441 is unexplained, so a maintainer cannot tell why the function runs directly when compinit has not run. Judgement call.
4. **FAQ.md:124-129**, severity **nit**. The fpath instruction does not say the `fpath=` line must come before `compinit`. A reader who places it after `compinit` gets no completions. Judgement call.

**(b) Baseline smells:**
- **Mysterious Name:** none. `funcstack` and `compdef` are standard zsh terms, and the comment cites the issue and PR.
- **Duplicated Code:** none. The two FAQ zsh paths share no logic.
- **Shotgun Surgery (weak):** the two FAQ zsh paths mirror the two branches at rg.zsh:441, so changing either needs an FAQ edit. This follows from documenting the behaviour; no action recommended.
- **Repeated Switches, Feature Envy, Data Clumps, Primitive Obsession, Speculative Generality, Message Chains, Middle Man, Refused Bequest, Divergent Change:** none present in this diff.

Correctness of the rg.zsh branch logic was not assessed under Standards.

## Spec

**Verified zsh behaviour** (scratch copies outside the repository; repository untouched):
- Sourcing after `compinit`, via `source <(cat rg.zsh)` with a stub `_arguments`: no error, `_comps[rg]=_rg`, and `_arguments` is not called at source time. R1 and the registration half of R2 hold.
- Autoloading `_rg` from fpath: `_arguments` is called, so the `funcstack[1] == _rg` path works. R2 holds for the fpath case.
- An interactive TAB press was not tested.

**(a) Requirements missing or partial**

1. **R1 partial.** `crates/core/flags/complete/rg.zsh`, line 442. When `compdef` is not defined, the script still calls `_rg "$@"`. Sourcing before `compinit` therefore still fails, with `_rg:341: command not found: _arguments` (reproduced). The spec says sourcing "must no longer fail with the `_arguments` … error". Severity: **important**. Cost: a `.zshrc` that sources the script before `compinit` errors on every shell start. Fix: in the no-`compdef` case, do nothing instead of calling `_rg`.

**(b) Scope creep**

2. **FAQ.md, lines 116–139.** The rewrite goes beyond the behaviour change. It makes the file-based approach "the recommended approach", adds an fpath instruction, and ranks the sourcing approach as slower. R3 only asks for the FAQ to reflect the behaviour. Severity: **nit**.

**(c) Implemented but wrong or inaccurate**

3. **FAQ.md, line 136.** The `.zshrc` snippet is `$ source <(rg --generate complete-zsh)`, with a `$ ` shell-prompt prefix. Copied into `.zshrc` it runs a command named `$`, which fails with `command not found: $` (reproduced). R3 asks for accuracy. Severity: **important**. Fix: drop the `$ ` prefix.
4. **FAQ.md, line 128.** The `fpath=($HOME/.zsh-complete $fpath)` instruction does not say it must come before `compinit`. Placed after `compinit`, the file is not picked up. Reasoned from zsh's `compinit` behaviour; not run. Severity: **nit**.
5. **FAQ.md, line 139.** "this approach is easier to setup, is generally slower" is ungrammatical ("set up"), and "generally slower" is an unquantified claim. Severity: **nit**.
6. **crates/core/flags/complete/rg.zsh, line 440.** The comment cites `pull/2957` as the PR. The spec gives only "closes #2956" and no PR number, so this reference could not be verified. Severity: **nit**.

No untracked files. No pre-existing bugs found in the touched areas.

## Summary

- **Standards:** 4 findings. Worst: **important**, FAQ.md:135 (`$ ` prompt copied into `.zshrc`).
- **Spec:** 6 findings. Worst: **important**, rg.zsh:442 (sourcing before `compinit` still fails with the `_arguments` error, partial R1).
