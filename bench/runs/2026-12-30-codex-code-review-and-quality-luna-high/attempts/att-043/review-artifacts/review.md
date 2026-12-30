## Review: feat(completion): support sourcing zsh completion dynamically

### Context

Reviewed `main...review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e`. The change makes a generated zsh completion script register `_rg` when sourced with zsh completion initialized, and adds zsh setup instructions to the FAQ.

### Findings

**Optional:** `FAQ.md:128-135` — The zsh instructions need to state where they belong relative to `compinit`. The `fpath` entry must be set before `compinit` discovers completion functions; the dynamic `source` command must run after `compinit` defines `compdef`. If users put either snippet on the wrong side of their existing `compinit` call, the saved completion may not be discovered or the source command can run `_rg` directly and reproduce the `_arguments` error this change is intended to fix. Please show the ordering or explicitly say to add the snippets on the appropriate side of `compinit`.

### Five-axis review

- **Correctness:** The guard supports dynamic sourcing when `compdef` is available and preserves direct execution for the test harness path. The FAQ ordering gap is noted above.
- **Readability & simplicity:** The condition is short and its comment explains why the behavior changes.
- **Architecture:** Completion registration stays in the generated completion script, where it belongs; no new dependency or abstraction is introduced.
- **Security:** No security issue found in the changed code.
- **Performance:** No material runtime issue found. The FAQ appropriately warns that sourcing the generated completion adds startup work.

### Verification

- Confirmed the checkout was clean on `review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e` before review commands; it remained clean afterward.
- `git diff --check main...review-head` passed.
- Could not run the zsh behavior check or the condition-inversion experiment because no `zsh` executable is available in the environment.
- Did not run Rust build or tests, which are unavailable under the task execution policy.

### Verdict

**Approve** — The change improves the documented setup and supports the requested dynamic sourcing flow when zsh completion is initialized. Clarifying the initialization order would make the FAQ instructions reliable across common `.zshrc` layouts.
