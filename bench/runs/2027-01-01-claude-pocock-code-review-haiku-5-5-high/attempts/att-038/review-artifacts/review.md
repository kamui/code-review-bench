## Standards

**1. `FAQ.md:135`** — judgement (documented-standard: FAQ shell-snippet convention)

Session lines carry a `$ ` prompt (lines 119–121), but rc-file snippets do not (the `fpath=` block has none). The new line 135 is an rc-file snippet with a prompt.

- Quote: `$ source <(rg --generate complete-zsh)`
- Explanation: copied into `.zshrc` as written, the `$` is run as a command and fails. The line is inconsistent with its neighbour in the same change.
- Suggested fix: drop the `$ ` prefix so it matches the `fpath=` block.

**2. `FAQ.md:138-140`** — judgement (prose quality; no written rule)

- Quote: `Note though that while this approach is easier to setup, is generally slower than the previous method`
- Explanation: the clause is ungrammatical ("while …, is"), and "setup" as a verb should be "set up".
- Suggested fix: "Note though that while this approach is easier to set up, it is generally slower than the previous method, …"

**Checked, no finding**

- `rustfmt.toml`: not applicable; no Rust files changed.
- Line width and indentation: every added line is 79 columns or fewer, no tabs, two-space indentation in `rg.zsh`. Conforms to the file's conventions.
- `rg.zsh` guard (lines 441–445): unquoted `$funcstack[1]` and `$+functions[compdef]` inside `[[ ]]` and `(( ))` follow the file's conventions.
- Comment gap (non-standard, for awareness): the comment at lines 437–440 describes only the compdef-available branch. The `! $+functions[compdef]` fallback is undocumented. `ci/test-complete` relies on that fallback: it sources the file with no compinit, so `_rg` runs and prints its args. If compdef were defined there, the `compdef _rg rg` branch would run instead and the test would fail. This is a coupling, not a standards breach.
- `CHANGELOG.md`: has an "Unreleased changes" section, but no written rule requires an entry per commit. Not reported.
- Baseline smells: none found in the diff. No duplication, no new identifiers that need renaming, no repeated switches, no speculative parameters.

**Standards count:** 2 findings (0 hard, 2 judgement).

## Spec

Spec source: the originating issue `BurntSushi/ripgrep#2956` and PR `#2957` body, both from the review packet (issue comments: none).

**1. `crates/core/flags/complete/rg.zsh:441`** (and the `_rg "$@"` call at line 442) — implemented-but-wrong

- Spec: "Before this commit, you would get an error after step 1. After this commit, it should work as expected." Issue #2956: `source <(rg --generate=complete-zsh)` fails with `_arguments:comparguments:327: can only be called from completion function`.
- Explanation: the guard's second clause, `(( ! $+functions[compdef] ))`, calls `_rg "$@"` directly whenever `compdef` is undefined. That is the case when the source line runs before `compinit` in `.zshrc`, or when `compinit` never runs. The completion body then runs outside the completion system and errors. The reviewer checked this with zsh 5.8.1 using the file from `review-head`: sourcing before `compinit` gives `_rg:341: command not found: _arguments`, rc=1. On a system where `_arguments` is loaded, the error would be the one from the issue. Sourcing after `compinit` works: `compdef` is defined, the `else` branch runs, and `_comps[rg]=_rg` is set, rc=0. So the fix works only when `compinit` runs first, and the code does not say so.
- Suggested fix: remove the `|| (( ! $+functions[compdef] ))` clause and make the non-autoload case a no-op when `compdef` is missing:

  ```zsh
  if [[ $funcstack[1] == _rg ]]; then
    _rg "$@"
  elif (( $+functions[compdef] )); then
    compdef _rg rg
  fi
  ```

  Checked in scratch: with no `compinit` this returns rc=0 and does nothing. The `$funcstack[1] == _rg` clause is the autoload path and should be kept.

**2. `FAQ.md:135`** — implemented-but-wrong (documentation)

- Spec: PR summary: "you can dynamically source completions in zsh by running `source <(rg --generate complete-zsh)`".
- Explanation: the FAQ tells users to add `$ source <(rg --generate complete-zsh)` to `.zshrc`, with the shell prompt `$ ` included. Pasted literally, the `$` becomes a command and errors. The FAQ also does not say the line must come after `compinit`, which finding 1 shows is required for it to work. A user who follows the FAQ before `compinit` gets an error.
- Suggested fix: drop the `$ ` prefix on line 135. State that the line must run after `compinit` (or apply the guard fix from finding 1 and document that completions are only registered once `compinit` has run).

**3. `FAQ.md:116-117` and `FAQ.md:138-140`** — scope-creep (uncertain)

- Spec: issue #2956: "I can put `rg --generate complete-zsh > /somewhere/in/fpath/_rg` and it works, but I'm hoping to avoid that." The PR asks for dynamic sourcing and does not mention documentation.
- Explanation: the FAQ commit now calls the file-based approach "the recommended approach" and says the dynamic approach is "generally slower" and "will add more time to loading your shell prompt". The reporter described the file approach as the workaround they wanted to avoid, and the change does not measure the slowdown it asserts. It is unclear whether this reframing is wanted; it is a judgement call about the project's recommendation.
- Suggested fix: either keep both methods as equal options without a ranking, or confirm the maintainer wants the file method recommended and drop the unmeasured performance claim.

**Not verified:** Test plan step 2 (TAB completion of `rg --generate=complete-zs`) was not run, since there is no interactive zle in the review environment. Only sourcing after `compinit` registering `rg` to `_rg` was confirmed.

**Spec count:** 3 findings (1 implemented-but-wrong in code, 1 implemented-but-wrong in docs, 1 uncertain scope-creep).

## Summary

- Standards: 2 findings (0 hard, 2 judgement). Worst within axis: `FAQ.md:135`, the `$ ` prompt prefix on an rc-file snippet.
- Spec: 3 findings (2 implemented-but-wrong, 1 uncertain scope-creep). Worst within axis: `crates/core/flags/complete/rg.zsh:441`, the `compdef`-undefined branch runs `_rg` outside the completion system.
