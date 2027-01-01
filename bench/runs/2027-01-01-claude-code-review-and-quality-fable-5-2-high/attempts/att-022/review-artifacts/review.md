## Review: feat(completion): support sourcing zsh completion dynamically (BurntSushi/ripgrep#2957)

**Verdict: Approve.** The change does what it claims and the `fpath` install path is unaffected. There are five comments, none blocking: four optional and one nit.

**Reviewed ref:** `review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e`, range `main...review-head` (merge-base `79cbe89deb1151e703f4d91b19af9cdcc128b765`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after the probes. The clone was not modified.

### Context

The generated zsh completion ended with an unconditional `_rg "$@"`, which is correct when the file is autoloaded from `fpath` but fails with `_arguments:comparguments: can only be called from completion function` when the file is sourced (#2956). The PR replaces that call with a guard at `crates/core/flags/complete/rg.zsh:441`:

- autoloaded as `_rg`, or `compdef` is not defined → run `_rg "$@"` as before;
- otherwise → `compdef _rg rg`.

`FAQ.md` gains the missing `fpath` step for the existing zsh instructions and documents `source <(rg --generate complete-zsh)` as an alternative.

The diff is 2 files, +29 / −4, one logical change. No dependencies are added and no code is orphaned.

### Tests

- The PR adds no automated test; its test plan is two manual steps.
- `ci/test-complete` is the only existing check on this file. It could not be run here because it needs a built `rg`, and `cargo build` / `cargo test` are unavailable.
- **The condition-inversion experiment was not performed.** The task does not explicitly permit testing a disposable copy of the target, and the suite cannot run. The mutation outcomes in finding 4 are predictions from reading, not results.
- In place of the suite I ran scratch probes on zsh 5.8.1, outside the clone. They used the head and base `rg.zsh` with `!ENCODINGS!` substituted, which is what `rg --generate complete-zsh` emits.

| Setup | Base | Head |
| --- | --- | --- |
| `fpath` autoload, first TAB on `rg --generate=complete-zs` | completes | completes |
| `source <(…)` after `compinit` | `comparguments` error, `$_comps[rg]` unset | no output, exit 0, `$_comps[rg]` is `_rg`, TAB completes |
| `eval "$(…)"` after `compinit`, also with `nounset` | not run | exit 0, `$_comps[rg]` is `_rg` |
| `source <(…)` before `compinit` | `_rg:341: command not found: _arguments` | same error |
| `ci/test-complete`'s sourcing step (`get_comp_args`) | not run | 341 spec lines |
| Lazy wrapper: `source` or `eval` inside a completion function | completes on first TAB | first TAB beeps, second completes |

### Findings

#### 1. Optional: `FAQ.md:124-136` — neither zsh snippet states where it must sit relative to `compinit`

*Introduced by this change (new FAQ text). The script behaviour behind it is pre-existing: base prints the same error when sourced before `compinit`.*

The one-liner only registers the completion when `compdef` already exists, that is, when `compinit` has run earlier in `.zshrc`. Sourced before `compinit`, or in a `.zshrc` with no `compinit`, the script takes the `! $+functions[compdef]` arm at `crates/core/flags/complete/rg.zsh:441` and calls `_rg` outside the completion system. Every shell start then prints `_rg:341: command not found: _arguments`, and `rg` is never registered: `$_comps[rg]` was still unset after a later `compinit`.

The `fpath` line has the opposite constraint. It must come before `compinit`; appended after it, for example below a framework's init line, it has no effect.

**Why it matters:** a reader who puts either snippet in the wrong place gets a startup error much like the one in #2956, or no completions and no message.

**Suggested fix:** say it in each sentence, e.g. "add `$HOME/.zsh-complete` to your `fpath` before `compinit` is called" and "add the following to your `$HOME/.zshrc` after `compinit`".

#### 2. Consider: `crates/core/flags/complete/rg.zsh:441` — loading the script from inside a completion function no longer completes on the first TAB

*Regression from this change; base completes on the first TAB in the same setup.*

`$funcstack[1] == _rg` is true only for an `fpath` autoload. When the script is sourced or `eval`'d from inside a completion function, `$funcstack[1]` is the sourced path (`/proc/self/fd/11`) or `(eval)`. The guard then takes the `compdef` branch and returns without completing.

I probed this with a lazy loader that avoids spawning `rg` at shell start: `_rg() { source <(rg --generate complete-zsh) }; compdef _rg rg`. Head beeps on the first TAB and completes from the second. Base completes on the first. The `eval "$(…)"` form of the wrapper behaves the same way.

**Why it matters:** the first completion attempt in each shell fails silently for anyone deferring the load, which is the setup that avoids the startup cost the FAQ warns about. It is a niche setup, hence "Consider".

**Suggested fix:** key the guard on the completion context instead of the function name:

```zsh
if (( $+compstate )) || (( ! $+functions[compdef] )); then
```

On zsh 5.8.1 this completed on the first TAB for `fpath` autoload, for `source` after `compinit`, and for the lazy wrapper. I did not check it on the older zsh versions the file still supports (below 5.4).

#### 3. Optional: `crates/core/flags/complete/rg.zsh:437-441` — the `! $+functions[compdef]` arm exists for `ci/test-complete`, and the comment does not say so

*Introduced by this change.*

The comment explains only the `compdef` branch. The second disjunct is there because `ci/test-complete:16` sources the file outside the completion system with `_RG_COMPLETE_LIST_ARGS=1` and needs `_rg` to run; that reasoning lives only in the review thread. For a real user the arm only produces the `_arguments` error described in finding 1.

The arm also makes the test depend on `compdef` being undefined in the harness shell. `ci/test-complete` runs under `#!/usr/bin/env zsh` without `-f`, so it reads `~/.zshenv`. With `compinit` loaded first, my emulation of `get_comp_args` produced 0 spec lines instead of 341, which the script reports as `Failed to get comp_args`. Base prints the specs either way. `compinit` in `.zshenv` is rare, so this is a robustness point, not a likely failure.

**Why it matters:** a reader cannot tell that the arm is load-bearing for CI, and the test result now depends on the developer's zsh startup files.

**Suggested fix:** add a line to the comment naming `ci/test-complete` as the reason for the fallback. To remove the environment dependence, `get_comp_args` could run `unfunction compdef 2>/dev/null` in its subshell before sourcing; that file is outside this diff.

#### 4. Optional: `crates/core/flags/complete/rg.zsh:441-445` — no automated check covers the branch this PR adds

*Test gap. The `compdef` branch is new in this change; the `fpath` autoload path was equally untested on base (pre-existing).*

`ci/test-complete` sources the script with `compdef` undefined, so it exercises the `! $+functions[compdef]` arm and nothing else. Predicted by reading, not run:

- Dropping the `!` from `(( ! $+functions[compdef] ))` sends the harness to `compdef _rg rg`, which is undefined there. The suite goes red.
- Changing `==` to `!=` in `[[ $funcstack[1] == _rg ]]`, or deleting the `else` branch, leaves the harness output unchanged. The suite stays green while completion breaks for every `fpath` install, or for the sourced case.

**Why it matters:** the feature this PR adds, and the autoload path every packaged install uses, can both regress without CI noticing.

**Suggested fix:** the missing test case is "sourcing after `compinit` registers `_rg` for `rg`". A cheap form for `ci/test-complete` is to run `zsh -f`, call `compinit -u -D`, source the generated script, and assert exit 0, empty stderr and `$_comps[rg] == _rg`. Run by hand with system completion directories removed from `fpath`, this passes on head and fails on base with the `comparguments` error.

#### 5. Nit: `FAQ.md:135`, `FAQ.md:138` — prompt prefix in a `.zshrc` snippet, and wording

*Introduced by this change.*

- Line 135: the snippet is introduced as a line to add to `.zshrc` but carries a `$ ` prompt. Pasted as shown, zsh reports `command not found: $` and the completion is never loaded. The `fpath=` snippet at line 128 has no prompt. Drop the `$ `.
- Line 138: "easier to setup, is generally slower" should read "easier to set up, it is generally slower".

### The five axes

- **Correctness:** the claimed behaviour holds on zsh 5.8.1: sourcing after `compinit` registers the completion and TAB works, and `fpath` autoload is unchanged. Findings 1 and 2 cover the cases that do not work.
- **Readability:** the guard is short and uses the idiom the zsh reviewer suggested. The comment covers half of the condition (finding 3).
- **Architecture:** the change stays in the hand-maintained completion script and fits its structure. The one coupling is the test-harness dependency in finding 3. `rg.zsh` is 645 lines, well under the size signal.
- **Security:** no new input handling or data flow. The documented `source <(rg …)` runs the output of whichever `rg` is first on `PATH` at every shell start, which is the normal trust model for this pattern. No finding.
- **Performance:** the `fpath` path gains one string comparison at first load. The sourced path spawns `rg` and parses the script on every shell start, which the FAQ states.

### Author's verification story

The PR body gives a two-step manual plan (source the script, then TAB-complete `rg --generate=complete-zs`) and states the before and after behaviour. My probes reproduce both. The thread shows the author ran `ci/test-complete` against an earlier revision and changed the guard to satisfy it. There is no recorded CI result for the head commit in the packet.

### Dead code

None identified. The unconditional `_rg "$@"` is replaced, not left behind.

### Checklist

#### Context
- [x] I understand what this change does and why

#### Correctness
- [x] Change matches spec/task requirements
- [ ] Edge cases handled — sourcing before `compinit` still errors (finding 1); lazy wrapper loses the first TAB (finding 2)
- [ ] Error paths handled — the no-`compdef` path prints an opaque `_arguments` error (findings 1 and 3)
- [ ] Tests cover the change adequately — finding 4

#### Readability
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [x] No unnecessary complexity

#### Architecture
- [x] Follows existing patterns
- [x] No unnecessary coupling or dependencies — minor test-harness coupling, finding 3
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it — not a refactor
- [x] No feature logic in shared modules; file stays within a healthy size

#### Security
- [x] No secrets in code
- [x] Input validated at boundaries — no new input
- [x] No injection vulnerabilities
- [x] Auth checks in place — not applicable
- [x] External data sources treated as untrusted — not applicable

#### Performance
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints — not applicable

#### Verification
- [ ] Tests pass — not run: `ci/test-complete` needs a built `rg`
- [ ] Build succeeds — not run: `cargo build` unavailable
- [x] Manual verification done — scratch zsh probes listed under Tests

#### Verdict
- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed

The change is a clear improvement over base: the sourced path goes from an error to a working completion, and the FAQ's `fpath` instructions are now complete enough to work. Finding 1 is the one I would take before merge, since it is a one-sentence fix to text this PR adds.
