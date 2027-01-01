# Review: feat(completion): support sourcing zsh completion dynamically (BurntSushi/ripgrep#2957)

**Reviewed ref:** `review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e`, which matches the PR head. `git status --short` was empty before and after the review. Range reviewed: `main...review-head`, merge-base `79cbe89deb1151e703f4d91b19af9cdcc128b765`. Files: `FAQ.md` (+20/−3 net), `crates/core/flags/complete/rg.zsh` (+9/−1).

**Context:** Fixes #2956. Running `source <(rg --generate complete-zsh)` in a shell with completions initialised called `_rg` directly, outside the completion context, and failed. The change wraps the trailing `_rg "$@"` in a guard. If the file is autoloaded as `_rg` (`$funcstack[1] == _rg`) or `compdef` is absent, `_rg` runs directly as before. Otherwise the file registers `compdef _rg rg`.

## Correctness: verified by experiment

Experiments ran on a disposable copy of `rg.zsh` in the work directory under zsh 5.8.1, with stubbed `compdef` and `_arguments`. The clone was not modified.

- Top-level `source` with `compdef` present: registers `_rg rg` and does not run `_arguments`. This is the fixed scenario.
- Autoload path (`autoload -Uz _rg; _rg`): takes the direct-call branch, as intended.
- `source` inside an unrelated function with `compdef` present: registers `_rg rg`.
- `ci/test-complete` style run (subshell, `compdef` undefined): direct-call path, output unchanged from the original.
- Mutant A, negation dropped from `(( ! $+functions[compdef] ))`: the `ci/test-complete` style run fails with `compdef: command not found`. Caught.
- Mutant B, first disjunct inverted to `[[ $funcstack[1] != _rg ]]`: top-level `source` with `compdef` present runs `_rg` again, so the reported bug returns. The `ci/test-complete` style output is identical to the original, so `ci/test-complete` stays green. Not caught.

Not run: `ci/test-complete` (needs a built `rg`), and `cargo build` / `cargo test` (no registry). The zsh results are reasoned from the zsh semantics plus the scratch harness above, not from the project's test suite.

## Findings

No pre-existing defects were flagged. The original defect, the unconditional `_rg "$@"`, is what this change fixes. All four findings below are introduced by, or untested in, this change.

**1. Required: `FAQ.md:135`.** The zshrc snippet in the new text has a `$ ` prompt prefix: `$ source <(rg --generate complete-zsh)`. Copied into `.zshrc` as written, the shell would try to run `$` as a command on every start. Remove the prompt prefix so the line reads `source <(rg --generate complete-zsh)`. The `$` prefix belongs only on the interactive examples above it.

**2. Consider: `crates/core/flags/complete/rg.zsh:441`.** No automated test exercises the new `compdef _rg rg` branch (lines 441–445). `ci/test-complete` always sources the file with `compdef` undefined, so it only reaches the direct-call path. Mutant B above re-creates the reported bug, and `ci/test-complete` still passes. Consider a check that sources the file with a stub `compdef` defined and asserts that `compdef` is called and `_rg` is not run.

**3. Consider: `FAQ.md:135`.** The new `source` line only works after completion init. If it runs before `compinit`, `compdef` is undefined, so the guard calls `_rg` directly. `_arguments` is also undefined at that point, so the line fails, which is the same class of failure the issue reports. The FAQ does not say to place the line after `compinit`. Consider adding that to the paragraph.

**4. Nit: `FAQ.md:138`.** The sentence "while this approach is easier to setup, is generally slower" is missing its subject and uses "setup" for the verb "set up". Suggested: "Note, though, that although this approach is easier to set up, it is generally slower and will add more time to loading your shell prompt."

## Other axes

- **Readability:** The guard and its comment are clear. The `funcstack` check is the only non-obvious part, and the comment links the issue.
- **Architecture:** Contained to one completion script and one FAQ section. No new dependencies.
- **Security:** No new input handling or external data flows.
- **Performance:** One extra `$+functions` lookup at source time. Negligible. The FAQ now notes that the `source` method adds shell start-up time.

## Verdict

**Approve.** The code change is correct for the fixed scenario, the autoload path and the existing test path. It improves the codebase. Finding 1 is a small required fix to the FAQ text and should land with or right after this change. Findings 2–4 are optional.
