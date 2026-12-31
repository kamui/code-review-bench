## Review: ripgrep #2957 — Support sourcing Zsh completion dynamically

### Context

The change lets users source generated completions after Zsh initializes its completion system. It preserves the installed `_rg` autoload path and the option dump used by CI.

### Findings

`FAQ.md:124–135` — The two `.zshrc` recipes need opposite placement around `compinit`. If it has already scanned `fpath`, adding the directory can leave `_rg` undiscovered. If the script is sourced before `compinit` defines `compdef`, `rg.zsh:441–442` calls `_rg` immediately and reaches `_arguments` outside completion. That failure predates this PR. The new instructions can still lead users into it. Tell readers to set `fpath` **before** `compinit` or run `source` **after** it. For shells without completion setup, show `autoload -Uz compinit && compinit` once.

`FAQ.md:135` — The FAQ tells readers to put this line in `.zshrc`. Pasting it verbatim makes Zsh try to run a command named `$`, so `source` never runs. Remove the prompt marker and show `source <(rg --generate complete-zsh)`.

**Consider:** `crates/core/flags/complete/rg.zsh:441–444` — `ci/test-complete:16` sets `_RG_COMPLETE_LIST_ARGS=1` and checks the option dump. The old unconditional `_rg` call also produced that dump, so this check misses the registration bug. Add a Zsh regression test that runs `compinit -D`, clears any existing `rg` mapping, sources the generated script, and checks for a successful return and `_comps[rg] == _rg`.

### Five-axis assessment

- **Correctness** — With `compdef` available, direct sourcing registers `_rg` for `rg`. The first autoload call still forwards `"$@"`. The two FAQ issues above affect setup.
- **Readability** — The dispatch is short. The FAQ clearly separates the two installation methods.
- **Architecture** — The change stays in the hand-maintained Zsh template and reuses the existing generator. No new dependencies or dead code.
- **Security** — The startup recipe assumes a trusted `rg` on `PATH`. The generator emits the embedded template with a bundled encoding list.
- **Performance** — Dynamic sourcing runs `rg` at each shell startup. The recommended file-based approach keeps loading lazy.

### Verification

I verified a clean `review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e` before and after review. The merge-base matched `main` at `79cbe89deb1151e703f4d91b19af9cdcc128b765`. `git diff --check main...review-head` passed.

I traced the generator, dispatch and CI check from source. The packet describes a manual Tab-completion check. No Zsh executable was available here to repeat it. The Rust build, Cargo tests and `ci/test-complete` were unavailable. I skipped condition inversion because the task did not explicitly authorize testing a modified disposable copy.

### Verdict

**Request changes** — Fix the initialization order and remove the prompt marker from the FAQ before merging. The regression test is optional.
