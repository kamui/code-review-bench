## Review: BurntSushi/ripgrep#2957 — dynamically source zsh completions

### Context

Reviewed `main...review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e`. The checkout was clean (`git status --short` had no entries). The change updates the zsh completion script to register `_rg` with `compdef` when sourced in an initialized completion system, while preserving direct invocation for the completion test harness, and documents both zsh installation approaches.

### Correctness

No findings. The new guard preserves the test harness path, which sources the script without `compdef`, and avoids calling `_rg` when `compdef` is available. The FAQ describes the generated completion file and dynamic sourcing option consistently with the implementation.

### Readability & Simplicity

No findings. The guard is short and its comment links to the motivating issue and pull request. The FAQ distinguishes the recommended `fpath` setup from the more convenient dynamic method and notes its startup cost.

### Architecture

No findings. The change stays within the existing zsh completion script and its FAQ documentation; it adds no dependencies or unrelated flow.

### Security

No findings. The change adds no new handling of untrusted input or security-sensitive behavior.

### Performance

No findings. Dynamic sourcing runs completion generation during shell startup, and the FAQ calls out that it is generally slower than the generated-file approach. The recommended file-based path remains available.

### Verification

The reviewed ref was clean and matched the requested head. The existing `ci/test-complete` harness sources the completion script without `compdef` to extract argument specs; the new guard preserves that path. I could not run the focused zsh check because `zsh` is not installed in this environment. Rust build and tests were unavailable under the task policy. The condition inversion experiment was not performed because the task does not explicitly permit testing a disposable copy.

### Verdict

**Approve** — no regressions found in the reviewed change. The functional zsh sourcing path could not be executed in this environment.
