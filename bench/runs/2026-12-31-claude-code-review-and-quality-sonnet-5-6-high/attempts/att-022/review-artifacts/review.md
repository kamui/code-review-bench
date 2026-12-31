## Review: feat(completion): support sourcing zsh completion dynamically (ripgrep#2957)

**Reviewed ref:** `855bfa6cdae4f4fe8762f892fc4957635397083e` (`review-head`), against merge-base `79cbe89deb1151e703f4d91b19af9cdcc128b765` (`main`). The tree was clean at that ref before and after the probes.

**Verdict: Request changes.** The code change works. One line of the new FAQ text fails if copied as instructed, and it is a two-character fix. The packet shows the PR as already merged, so this would be a follow-up.

The new guard in `rg.zsh` fixes #2956. In zsh 5.8.1, `source <(…)` and `eval` after `compinit` fail on `main` and register `_rg` on the head. TAB completion of `--generate=complete-zs` worked on the first press with both the sourced and the `fpath` install.

### Findings

#### 1
`FAQ.md:135`: **The `.zshrc` line includes a `$ ` prompt.** The text says to add this to `$HOME/.zshrc`, but the block reads `$ source <(rg --generate complete-zsh)`. Pasted as written, zsh reports `command not found: $` and completion is not loaded. Drop the `$ `, as the `fpath=` block just above already does:

```zsh
source <(rg --generate complete-zsh)
```

#### 2
**Consider:** `FAQ.md:124-136`: **Say where these lines go relative to `compinit`.** Neither new snippet mentions it, and both depend on it:
- If the `source` line runs before `compinit`, or without it, you get `_rg:…: command not found: _arguments`. Completion stays unregistered even if `compinit` runs later. `main` fails here too, so this is not a code regression, but the FAQ now recommends the line.
- If `fpath=(…)` comes after `compinit`, there is no error and no completion.

One sentence would cover both: "The `fpath` line must come before `compinit` runs, and the `source` line must come after it."

#### 3
**Optional:** `crates/core/flags/complete/rg.zsh:441`: **No test covers the new `compdef` path.** `ci/test-complete` sources the script in a non-interactive shell where `compdef` is undefined, so it takes the `! $+functions[compdef]` branch whatever `$funcstack[1]` says.

I inverted `== _rg` to `!= _rg` in a disposable copy. My reproduction of the test's sourcing step still passed (341 specs), while sourcing after `compinit` broke and the first TAB on an `fpath` install did nothing. Two cases are missing, and neither needs the `rg` binary:
- After `compinit`, sourcing the script exits 0 and sets `$_comps[rg]` to `_rg`.
- With the script installed as `_rg` on `fpath`, the first TAB completes.

#### 4
**Nit:** `crates/core/flags/complete/rg.zsh:437`: **The comment describes only half of the condition.** It says the completion function isn't run when the file is sourced by itself. It is run in that case if `compdef` is undefined, which `ci/test-complete` relies on. Suggested wording: "Call `_rg` when autoloaded from `fpath`, or when `compdef` is unavailable (`ci/test-complete` relies on this). Otherwise we're being sourced, so just register `_rg`."

#### 5
**Nit:** `FAQ.md:138-139`: **Grammar.** "while this approach is easier to setup, is generally slower" should read "while this approach is easier to set up, it is generally slower".

### Other axes
- **Architecture and readability:** the `funcstack` / `compdef` dispatch is small, sits in the script that owns the behaviour, and links to the issue. Nothing else to raise beyond finding 4.
- **Security:** no findings. The sourced text is built into `rg` from the static script and encodings list, with no user input. Sourcing it trusts the installed `rg` binary, which you already run.
- **Performance:** no findings. The FAQ notes that sourcing adds shell startup time. I did not measure it.

### Verification
- **Author's story:** a two-step manual test plan in the PR body. No test output or build result is included, and no test was added.
- **What I ran:** scratch zsh probes on copies of the base and head scripts in the work directory, with `!ENCODINGS!` substituted as `zsh.rs` does. System-installed completions were kept off `fpath` for the probes reported here.
- **Condition inversion:** run on disposable copies against those probes, not against the real suite. Changing `||` to `&&`, or negating the `compdef` test, made the reproduced sourcing step fail. Inverting the `funcstack` test did not (finding 3).
- **Not run:** `cargo build`, `cargo test` and `ci/test-complete` were unavailable, so I have no build or test-suite result. Only zsh 5.8.1 was tried.
