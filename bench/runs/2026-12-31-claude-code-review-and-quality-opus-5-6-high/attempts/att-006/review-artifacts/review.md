# Review: feat(completion): support sourcing zsh completion dynamically (`BurntSushi/ripgrep#2957`)

**Verdict: Request changes.** The `rg.zsh` change is correct and fixes #2956. The two required changes are both small edits to the new FAQ instructions, which don't work as written.

**Reviewed ref:** `review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e`, against merge-base `79cbe89deb1151e703f4d91b19af9cdcc128b765`. The checkout was clean and `HEAD` matched the PR head.

## Required changes

Both are in text this PR adds.

### 1

**`FAQ.md:135`: remove the `$ ` prompt from the line users are told to put in `.zshrc`.**

The text says "add the following to your `$HOME/.zshrc` file", but the block is `$ source <(rg --generate complete-zsh)`. Pasted as written, every new shell prints `.zshrc:3: command not found: $`, and `rg` completion is never registered. I reproduced both. The `.zshrc` block just above it (line 128) correctly has no prompt.

```zsh
source <(rg --generate complete-zsh)
```

### 2

**`FAQ.md:124-136`: say where these lines go relative to `compinit`.**

Both new `.zshrc` snippets depend on their position, and the FAQ doesn't mention it. On head, with zsh 5.8.1:

| `.zshrc` | Result |
| --- | --- |
| `source <(...)` after `compinit` | Works |
| `source <(...)` before `compinit`, or without it | `_rg:341: command not found: _arguments` at every startup, and no completion |
| `fpath=(...)` before `compinit` | Works |
| `fpath=(...)` after `compinit` | No error and no completion |

The second row happens because `compdef` doesn't exist yet, so the guard in `rg.zsh` falls through to calling `_rg`. That is the same kind of startup error #2956 reported. One sentence per snippet fixes it: the `fpath` line must come before `autoload -Uz compinit && compinit`, and the `source` line must come after it.

## Optional and informational

### 3

**Optional:** **`crates/core/flags/complete/rg.zsh:441-445`: nothing in CI tests the new sourcing behavior.**

`ci/test-complete` sources the file in a shell without `compdef`, so it always takes the `_rg "$@"` branch. A trace of head confirms this. The `compdef _rg rg` line could be deleted or broken and CI would stay green. The missing case is "sourcing after `compinit` registers `_rg` for `rg`". This check, added to `ci/test-complete`, covers it:

```zsh
check_sourcing() {
    setopt local_options unset
    (
        autoload -Uz compinit && compinit -D -u 2>/dev/null
        unset '_comps[rg]'
        source $1 && [[ ${_comps[rg]} == _rg ]]
    )
}
```

I ran it against both versions of the script. It fails on `main` with the `comparguments` error and passes on `review-head`.

### 4

**Nit:** **`FAQ.md:138-139`: the sentence is missing its subject.** "while this approach is easier to setup, is generally slower" should read "while this approach is easier to set up, it is generally slower".

### 5

**FYI:** **`crates/core/flags/complete/rg.zsh:441`: the guard assumes the installed file is named `_rg`.** If someone saved it under another name, such as `_ripgrep`, the first TAB in each shell now only registers the completion and offers nothing. The second TAB works. On `main` the first TAB worked. The FAQ, release archives, deb package and Homebrew formula all use `_rg`, so no change is needed.

## Five axes

- **Correctness:** The code does what the issue asks. After `compinit`, both `source <(...)` and `eval "$(...)"` start without errors, and `rg --generate=complete-zs<TAB>` completes on the first TAB. Installing `_rg` on `fpath` still works on the first TAB. The problems are in the documentation (1 and 2).
- **Readability:** The guard is short, and its comment links the issue and PR.
- **Architecture:** One script still serves autoloading, sourcing and the CI check. The change is small and stays in the file that owns the behavior.
- **Security:** No concerns. The user sources output from their own `rg` binary.
- **Performance:** Autoloading gains only a trivial check. Sourcing runs `rg` at every shell startup, and the FAQ says so.

## Verification

- **How I tested:** I ran interactive zsh 5.8.1 sessions on a pseudo-terminal, using scratch copies of the base and head scripts. A stub `rg` printed the script with the encodings filled in. Each session had a fresh home directory, and the machine's own `_rg` was removed from `fpath`.
- **Before and after:** On `main`, sourcing after `compinit` gives `_arguments:comparguments:325: can only be called from completion function`, and completion doesn't work. On head, both are fixed.
- **Existing CI path:** Sourcing the script the way `ci/test-complete` does gives identical option output on base and head (341 lines).
- **Not run:** `cargo build`, `cargo test` and the full `ci/test-complete`, because no built `rg` was available. I have no evidence that the build or test suite passes.
- **Condition inversion not performed:** The task didn't explicitly permit mutating a copy, and the suite can't run here. Finding 3 relies on the trace of the unmodified script instead.
- **Pre-existing problems:** None to report separately. The `comparguments` error exists on the base, and this PR fixes it for shells that have already run `compinit`.
