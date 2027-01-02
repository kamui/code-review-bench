# Code review: `main...review-head` (ripgrep#2957, zsh dynamic completion)

Fixed point: `main` (79cbe89). Head: `review-head` (855bfa6). Commits: 7c2a7b0, 855bfa6. Files: `FAQ.md`, `crates/core/flags/complete/rg.zsh`. Spec source: originating issue #2956 and the PR body, both included in the packet.

## Standards

1. **FAQ.md:135** · axis: standards · kind: hard violation (internal convention; no written rule, so borderline) · rule: the FAQ's own `$ ` prompt convention
   Quoted: `$ source <(rg --generate complete-zsh)`
   The `$ ` prompt marks interactive-session commands everywhere else in this FAQ (FAQ.md:103, 105, 111, 113, 121, 144). The rc-file snippet directly above it (FAQ.md:128, `fpath=($HOME/.zsh-complete $fpath)`) omits the prompt, and the text says to add this line to `$HOME/.zshrc`. Copied verbatim, the `$` gets into the rc file and the line will not run.

2. **FAQ.md:138-139** · axis: standards · kind: judgement call (prose clarity; no documented style rule covers FAQ prose) · rule: n/a
   Quoted: `Note though that while this approach is easier to setup, is generally slower than the previous method, and will add more time to loading your shell prompt.`
   The clause "while this approach is easier to setup, is generally slower" has a doubled subject and no clear predicate. It should read roughly "Note though that, while this approach is easier to set up, it is generally slower…".

3. **crates/core/flags/complete/rg.zsh:437-441** · axis: standards · kind: judgement call · rule: comment clarity (smell: opaque condition)
   Quoted:
   ```
   # Don't run the completion function when being sourced by itself.
   ...
   if [[ $funcstack[1] == _rg ]] || (( ! $+functions[compdef] )); then
   ```
   The comment describes only the `else` path (register with `compdef`). It does not explain the `funcstack[1] == _rg` disjunct, which is what makes the autoload/first-load path call `_rg`. A reader cannot tell from the comment which branch handles which case.

Checked, no finding:
- CHANGELOG.md: the two commits add no changelog entry. RELEASE-CHECKLIST.md makes CHANGELOG updates a release-time step, and the existing TBD section covers unreleased work, so this is not a violation.
- rg.zsh indentation and quoting: the new lines use two-space indentation and add no unnecessary quotes, matching the CONVENTIONS block at rg.zsh:557-596.
- Duplicated Code, Feature Envy, Shotgun Surgery, Middle Man and other baseline smells: none found in the two-line guard or the FAQ rewrite.

## Spec

Requirements checked: R1 `source <(rg --generate complete-zsh)` must no longer error with "can only be called from completion function". R2 after sourcing, `rg --generate=complete-zs<TAB>` completes (`compdef` registration). R3 autoloaded use of `_rg` still runs the completion directly.
Status: R1 partial (finding 1). R2 met. R3 met. The reviewer ran a scratch zsh 5.8.1 test with `-f`: without compinit, sourcing reproduces the issue's exact error; with compinit, top-level and nested sourcing register `_rg`; a direct `_rg` call from an autoloaded copy runs the body without `compdef`; `_RG_COMPLETE_LIST_ARGS=1` without compinit runs the body (the path `ci/test-complete` relies on).

1. **rg.zsh:441-442** (comment at 437-440) · axis: spec · category: a (partial requirement)
   Spec: "must no longer error with "can only be called from completion function" (must be sourceable in a non-completion context)."
   The `|| (( ! $+functions[compdef] ))` branch runs `_rg "$@"` whenever compinit has not run. In that case `source <(rg --generate complete-zsh)` in `.zshrc` still fails with the exact error from the issue (reproduced in the scratch test). The branch exists so `ci/test-complete:16` can source the file in a subshell with `_RG_COMPLETE_LIST_ARGS=1` and no `compdef`. The guard comment "Don't run the completion function when being sourced by itself" does not describe this case. A fix would gate the fallback on `-n $_RG_COMPLETE_LIST_ARGS` instead of on the absence of `compdef`, so plain sourcing before compinit becomes a no-op.

2. **FAQ.md:133-135** · axis: spec · category: c (implemented, but the doc claim is wrong)
   Spec: "Now, you can dynamically source completions in zsh by running `source <(rg --generate complete-zsh)`."
   The FAQ says to add the `source` line to `.zshrc` as an alternative to the file approach, with no mention that compinit must run first. Per finding 1, a `.zshrc` that sources before compinit reproduces the error. The fpath example at FAQ.md:124-128 has the same gap: the `_rg` file is only picked up once compinit runs.

3. **FAQ.md:135** · axis: spec · category: c (doc accuracy, minor)
   Spec: "Now, you can dynamically source completions in zsh by running `source <(rg --generate complete-zsh)`."
   The example is shown as `$ source <(...)` in a block that the text says goes into `.zshrc`. Copying the `$ ` prefix into `.zshrc` would fail. The other `.zshrc` block (line 128) has no prompt prefix, so the two are inconsistent.

4. **FAQ.md:138-139** · axis: spec · category: c (claim not backed by evidence)
   Spec: "Now, you can dynamically source completions in zsh by running `source <(rg --generate complete-zsh)`."
   The FAQ says the sourcing approach "is generally slower" and "will add more time to loading your shell prompt." No measurement or test in the diff supports this. The mechanism (spawning `rg` on every shell start) makes a slowdown plausible, but "generally" is unverified. The sentence is also ungrammatical.

5. **FAQ.md:116-130** · axis: spec · category: b (behaviour not asked for)
   Spec: "Summary: Previously, you needed to save the completion script to a file and then source it. Now, you can dynamically source completions in zsh..."
   The PR adds sourcing as an option. The FAQ rewrite instead makes the file approach "the recommended approach," adds a new fpath section, and demotes sourcing to a slower alternative. The PR body does not ask for this reframing. This is a judgement call, so low severity. The typo fix "completes" to "completions" (FAQ.md:99) is in scope.

## Summary

- Standards: 3 findings (1 hard violation by internal convention, 2 judgement calls). Worst within the axis: FAQ.md:135, the `$ ` prompt copied into the `.zshrc` snippet.
- Spec: 5 findings (1 partial requirement, 3 doc-accuracy or unsupported claims, 1 unrequested reframing). Worst within the axis: rg.zsh:441, the fallback still reproduces the issue's error when sourced before compinit.
