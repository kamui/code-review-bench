## Review: feat(completion): support sourcing zsh completion dynamically (BurntSushi/ripgrep#2957)

**Verdict: Request changes.** The script change works. The new FAQ instructions need two small fixes. The packet shows the PR as already merged, so these would go in a follow-up.

**Reviewed ref:** `855bfa6cdae4f4fe8762f892fc4957635397083e` (`review-head`), against merge-base `79cbe89deb1151e703f4d91b19af9cdcc128b765`. The checkout was clean at the start and after testing.

**Context:** `source <(rg --generate complete-zsh)` used to fail because the script always called `_rg`. It now registers `_rg` with `compdef` when sourced, and still calls it when autoloaded or when `compdef` is missing. This addresses #2956, provided the line runs after `compinit`.

### Findings

**`FAQ.md:135` — The `.zshrc` snippet includes a `$` prompt, so pasting it breaks.** (Required; introduced by this change)

The text says to add this to `$HOME/.zshrc`, but the line is `$ source <(rg --generate complete-zsh)`. I put that exact line in a file and sourced it: `command not found: $`, status 127, and `rg` completion was not registered. The `fpath=` snippet just above correctly has no prompt.

Fix: `source <(rg --generate complete-zsh)`

**`FAQ.md:124-135` — Neither zsh method says where the line must go relative to `compinit`.** (Required; new instructions)

The two methods need opposite placement:
- The `fpath=(...)` line must come **before** `compinit`. When I added it after, `_comps[rg]` stayed unset and nothing was printed.
- The `source <(...)` line must come **after** `compinit`. When I sourced it before, it failed with `_rg:341: command not found: _arguments`, status 1, and nothing was registered. This happens because `compdef` is not defined yet, so the script calls `_rg` directly. The base script also fails when sourced, so this is a remaining limit of the feature, not a regression.

Someone who appends either line to the end of an existing `.zshrc` will be right for one method and wrong for the other. Suggested text: "Add the `fpath` line before your `compinit` call. If you use `source` instead, put it after `compinit` (add `autoload -Uz compinit && compinit` if you don't call it yet)."

**Optional: `crates/core/flags/complete/rg.zsh:441-445` — No test covers the behaviour this change adds.**

`ci/test-complete` only sources the script without `compdef`. I mimicked that step on scratch copies:

| Mutation of the condition | Sourcing step | Real effect |
|---|---|---|
| `== _rg` changed to `!= _rg` | still passes | `source` after `compinit` fails again with the original `comparguments` error |
| first clause removed | still passes | when autoloaded from `fpath`, the first TAB does not complete |
| `\|\|` changed to `&&` | fails (`command not found: compdef`) | caught |
| `!` dropped | fails (`command not found: compdef`) | caught |

The first missing case is "source after `compinit` registers `_rg`". This command passed on head and failed on base and on the `!=` mutant (I used `cat <script>` in place of the `rg` call):

```zsh
zsh -f -c 'fpath=(${fpath:#*(vendor|site)*}); autoload -Uz compinit; compinit -u -D
  source <(target/debug/rg --generate complete-zsh) && [[ ${_comps[rg]-} == _rg ]]'
```

Keep the `fpath` filter: an installed system `_rg` registers `_comps[rg]` and hides a failure, as happened in my first run. The second missing case is "autoloaded from `fpath`, the first TAB completes", which needs a `zpty`-driven test.

**Nit: `crates/core/flags/complete/rg.zsh:437-441` — The comment doesn't explain the `! $+functions[compdef]` clause.**

The comment says not to run the function when sourced, but this clause does run it when sourced without `compdef`. The review thread shows it exists so that `ci/test-complete` keeps working. Add a line such as: "Without `compdef` (e.g. when `ci/test-complete` sources this file), call `_rg` directly."

**Nit: `FAQ.md:138-139` — Grammar.**

"while this approach is easier to setup, is generally slower" should be "while this approach is easier to set up, it is generally slower".

### Five axes

- **Correctness:** Sourcing and `eval` after `compinit` work, as does autoload from `fpath`. The gaps are in the documentation and test coverage above.
- **Readability:** The condition is short and clear apart from the comment nit.
- **Architecture:** The change stays inside the hand-maintained completion script, and the generator is unchanged. It adds no dependencies or duplication, and I found no dead code.
- **Security:** No concern found. `source <(rg ...)` executes output from whichever `rg` is on `PATH`.
- **Performance:** The `source` method runs `rg` and parses the script at every shell start. The FAQ says it is slower. I did not measure it.

### Verification

Run with zsh 5.8.1 on scratch copies of the script, with `!ENCODINGS!` substituted, outside the clone:

| Scenario | Result |
|---|---|
| Base: `source` after `compinit` | fails with `comparguments` error (the reported bug) |
| Head: `source` after `compinit` | succeeds, `_comps[rg]=_rg` |
| Head: `eval` after `compinit` | succeeds |
| Head: TAB on `rg --generate=complete-zs`, sourced and autoloaded | completes to `complete-zsh` on the first TAB |
| Head: sourcing step of `ci/test-complete` | emits the argument specs (341 lines) |

- **Condition mutations:** done on disposable copies in the work directory; results are in the test finding.
- **Not run:** `cargo build`, `cargo test` and the full `ci/test-complete` comparison against `rg --help`, which were unavailable. This review does not establish that the build or test suite passes.
- **Author's evidence:** the PR body gives a two-step manual test plan and states the before and after behaviour. It does not report build or CI results.
