## Review: feat(completion): support sourcing zsh completion dynamically (#2957)

**Verdict: Request changes.** The shell change works and fixes #2956. The new FAQ instructions need two small corrections, because following them as written can leave users without completions.

**Reviewed ref:** `review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e`, against merge-base `79cbe89deb1151e703f4d91b19af9cdcc128b765`. The checkout was clean before and after the review.

### Findings

#### 1. Required

`FAQ.md:135`: Drop the leading `$` from the line users are told to add to `.zshrc`.

The text says to "add the following to your `$HOME/.zshrc` file", but the snippet is `$ source <(rg --generate complete-zsh)`. Pasted as written, zsh reports `.zshrc:3: command not found: $` at every shell start and registers no completion. I confirmed this in a scratch `.zshrc`. The `fpath=` snippet just above, also meant for `.zshrc`, correctly has no prompt marker.

```zsh
source <(rg --generate complete-zsh)
```

#### 2. Required

`FAQ.md:124-136`: Say where each `.zshrc` line goes relative to `compinit`. The two methods need opposite positions, and the wrong one fails.

| Snippet | Before `compinit` | After `compinit` |
|---|---|---|
| `fpath=(...)` | works | `rg` is not registered, with no error |
| `source <(rg ...)` | `_rg:341: command not found: _arguments`, not registered | works |

A user who puts both kinds of line in the same place will get one of these failures. With no `compinit` at all, the `source` method fails the same way as in the "before" column. Suggested wording: "add this **before** `compinit` is called" for `fpath`, and "add this **after** `compinit` is called" for `source`.

#### 3. Optional

**Optional:** `crates/core/flags/complete/rg.zsh:441-445`: A missing `compdef` is treated as "run the completion function now", which is only right for `ci/test-complete`.

For a user who sources the script before `compinit`, this branch calls `_rg` outside a completion context. They get `_rg:341: command not found: _arguments`, which doesn't point to the cause. The base fails the same way in this case, so it is not a regression, but sourcing is now a documented method. Testing for the CI listing mode explicitly separates the two cases:

```zsh
if [[ $funcstack[1] == _rg || -n ${_RG_COMPLETE_LIST_ARGS-} ]]; then
  _rg "$@"
elif (( $+functions[compdef] )); then
  compdef _rg rg
else
  print -u2 'rg: run compinit before sourcing this completion script'
fi
```

I ran this version in a scratch copy. Autoloading from `fpath` and sourcing after `compinit` both still complete, and the option listing that `ci/test-complete` consumes is byte-identical.

#### 4. Optional

**Optional:** `crates/core/flags/complete/rg.zsh:444`: No test runs the new `compdef _rg rg` branch, which is the feature itself.

`ci/test-complete` sources the script without loading `compinit`, so it always takes the `_rg "$@"` branch. If the `else` branch broke, CI would stay green. The missing case is "sourcing after `compinit` registers `_rg` for `rg`". A small addition to `ci/test-complete` would cover it:

```zsh
( autoload -Uz compinit; compinit -u -D; source $_rg; [[ ${_comps[rg]-} == _rg ]] )
```

Run standalone in `zsh -f`, with `fpath` limited to the stock zsh functions, this check passes on the head and fails on the base with the error from #2956. Without that `fpath` limit, an `_rg` already installed on the system would make it pass regardless.

#### 5. Nit

**Nit:** `FAQ.md:138-139`: The sentence is missing its subject, and "setup" should be the verb "set up". Suggested: "Note though that while this approach is easier to set up, it is generally slower than the previous method and will add more time to loading your shell prompt."

#### 6. FYI

**FYI:** `crates/core/flags/complete/rg.zsh:441`: Completion files saved under a name other than `_rg` now lose their first <kbd>Tab</kbd>.

With the script installed as `_ripgrep` on `fpath`, the first completion attempt in a shell only runs `compdef` and offers nothing; later attempts work. On the base the first attempt works. This is a small regression, but every installer in this repository and the FAQ use the name `_rg`, so no action is needed.

### Five axes

- **Correctness:** Sourcing after `compinit` now registers and completes, including through `eval` inside a function. Normal autoloading from `fpath` still works on the first attempt. The problems are in the documentation (findings 1 and 2).
- **Readability:** The guard is short and its comment links the issue and PR. Finding 3 covers the one unclear case.
- **Architecture:** The change stays in the hand-maintained zsh script and needs no Rust changes.
- **Security:** No concerns. The sourced text comes from the user's own `rg` binary.
- **Performance:** Autoloading gains only a trivial check. The FAQ already discloses the startup cost of the `source` method.

**Pre-existing or regression:** Findings 1, 2 and 5 are in text this PR adds. Finding 3 is a pre-existing failure that the new guard keeps. Finding 4 is a coverage gap for new code. Finding 6 is a minor regression.

### Verification

- **Run:** zsh 5.8.1 probes on scratch copies of the head and base scripts, with the encodings placeholder filled in and a stub `rg` that prints the script. They used interactive shells, real <kbd>Tab</kbd> presses and `fpath` limited to the stock zsh functions.
- **Before and after:** The base reproduces the #2956 error (`_arguments:comparguments:325: can only be called from completion function`). The head completes `--hostname-b` in 3 of 3 attempts.
- **CI listing mode:** The head and base print the same 341 lines when sourced the way `ci/test-complete` does it.
- **Not run:** `cargo build`, `cargo test` and `ci/test-complete`, because no built `rg` was available. I did not check completions that call the real binary, such as `--type`.
- **Condition inversion experiment not performed:** The task does not explicitly permit it, and the suite that would judge it cannot run here. Finding 4 comes from reading `ci/test-complete`.

### Checklist

- [x] Context understood; change matches the issue
- [ ] Documentation is correct as written (findings 1 and 2)
- [ ] Tests cover the new branch (finding 4)
- [x] Readability, architecture, security and performance acceptable
- [ ] Build and test suite pass (not run)
- [ ] **Approve**
- [x] **Request changes**: fix findings 1 and 2; the rest are optional
