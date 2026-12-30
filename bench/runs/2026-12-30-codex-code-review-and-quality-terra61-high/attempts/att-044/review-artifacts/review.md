## Review: support sourcing zsh completion dynamically

### Findings

- **FAQ.md:135** — Required: Remove the prompt marker from the `.zshrc` snippet. Copying `$ source <(rg --generate complete-zsh)` into the file runs a command named `$` instead of sourcing the completion, so the documented setup fails. Use `source <(rg --generate complete-zsh)`.

- **FAQ.md:124** — Required: Explain where these lines belong relative to `compinit`. The `fpath` entry needs to be present when `compinit` scans completion directories, while the direct `source` must run after `compinit` defines `compdef`. With the reverse ordering, the former does not register `_rg`, and the latter falls through to `_rg "$@"` outside a completion context. Document both orderings and the need to initialize completion.

- **crates/core/flags/complete/rg.zsh:441** — Required: Add a regression test for direct sourcing after `compinit` and for the existing autoloaded completion path. `ci/test-complete` sources the file without `compdef` to list options, so it exercises the fallback but never checks that direct sourcing registers `_rg` for `rg`; the new feature can break without that test noticing.

### Five-axis assessment

- **Correctness:** The direct-sourcing setup and its initialization requirements need documentation fixes and regression coverage. Failure to source before this change is pre-existing; the incomplete new instructions and missing coverage are introduced here.
- **Readability:** The dispatch is compact and its purpose is understandable.
- **Architecture:** The change stays within the completion script and adds no dependencies.
- **Security:** No security issue identified in the changed code.
- **Performance:** No material regression identified; the FAQ notes the startup cost of generating completions on each shell startup.

### Verification

The checkout was clean and `HEAD` matched reviewed ref `review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e`. Reviewed the diff and `ci/test-complete`. The PR packet describes a manual test but does not report a build or automated test result. The completion test and Rust build were unavailable under the execution policy. Although the packet says zsh is installed, `zsh` was not found on PATH, so the attempted shell checks could not run. The condition inversion experiment was not performed: the task does not explicitly permit testing a disposable copy in the private work directory.

### Verdict

**Request changes** — Fix the startup instructions and add coverage for the new registration behavior before merging.
