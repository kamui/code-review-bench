## Review: BurntSushi/ripgrep#2957 — feat(completion): support sourcing zsh completion dynamically

### Context

Reviewed the committed range `main...review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e`. The change updates the zsh completion script so it can register `_rg` when sourced with `compdef` available, and documents both fpath-based and dynamic loading.

### Findings

- **Nit — FAQ.md:135:** The command is described as a line to add directly to `.zshrc`, but it includes `$`, the prompt marker used in the surrounding command examples. Putting that line verbatim in `.zshrc` makes the shell try to execute the prompt marker as part of the command, so the documented setup can fail. Remove the leading `$` from this config snippet: `source <(rg --generate complete-zsh)`.

This is a regression in the new documentation. I found no pre-existing issue in the reviewed change that needs to be reported.

### Five-axis review

- **Correctness:** The completion guard appears consistent with the script’s existing use as an autoloaded completion and with the test helper’s explicit `_RG_COMPLETE_LIST_ARGS` path. The FAQ snippet has the issue described above.
- **Readability & simplicity:** The guard is small and its purpose is explained in a comment. The FAQ distinguishes the setup methods and notes the startup-time tradeoff.
- **Architecture:** The registration logic remains in the zsh completion script, where it belongs. No new dependency or unnecessary abstraction is introduced.
- **Security:** No security regression found in the changed code.
- **Performance:** The FAQ accurately notes that sourcing and generating on shell startup is slower than using a generated completion file.

### Verification

The reviewed checkout was clean (`git status --short` empty) and `HEAD` matched `855bfa6cdae4f4fe8762f892fc4957635397083e` on `review-head`. The shell execution check could not run because `zsh` is unavailable in this environment. `cargo build` and `cargo test` are unavailable under the task policy. I did not perform the condition-inversion experiment because the task does not explicitly permit testing an inverted condition in a disposable copy.

### Verdict

**Approve** — the change improves code health overall. Fixing the optional documentation nit would make the new setup snippet safe to copy into `.zshrc`.
