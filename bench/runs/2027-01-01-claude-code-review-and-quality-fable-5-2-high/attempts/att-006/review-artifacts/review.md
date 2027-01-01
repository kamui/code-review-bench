## Review: feat(completion): support sourcing zsh completion dynamically (BurntSushi/ripgrep#2957)

**Verdict: Approve.** The change does what it says: after `compinit`, `source <(rg --generate complete-zsh)` now registers the completion instead of erroring, and the normal `fpath` install still completes on the first `<TAB>`. Nothing below is required before merge; the first three comments are the ones worth acting on.

**Reviewed ref:** `review-head` at `855bfa6cdae4f4fe8762f892fc4957635397083e`, range `main...review-head` (merge-base `79cbe89deb1151e703f4d91b19af9cdcc128b765`). `git status --short` was empty and `git rev-parse HEAD` matched the PR head before and after the probes. The clone was not modified.

### Context

- [x] I understand what this change does and why

Issue #2956: sourcing the generated zsh script fails with `_arguments:comparguments: can only be called from completion function`, because the file ends by calling `_rg "$@"` unconditionally. The PR replaces that call with a conditional at `crates/core/flags/complete/rg.zsh:441-445`: run `_rg` when the file is being autoloaded as `_rg` or when `compdef` does not exist, otherwise register with `compdef _rg rg`. `FAQ.md` gains the missing `fpath` step for the existing method and documents the new `source` method. 2 files, +29/−4, two commits with clear messages.

### Findings

Ordered by leverage. Each is labelled as a regression or not.

#### Comment 1

**Consider:** `FAQ.md:124-136` — the two zsh methods have opposite ordering requirements relative to `compinit`, and the new text states neither. (Correctness of new documentation; the underlying behaviour is not a regression.)

- The `fpath=($HOME/.zsh-complete $fpath)` line only works if it runs *before* `compinit`. Placed after it (for example appended to the end of a `.zshrc` that has already loaded a framework), nothing happens and nothing is printed: in a scratch interactive shell with `compinit` followed by the `fpath` line, `rg --generate=complete-zs<TAB>` just beeps.
- The `source <(rg --generate complete-zsh)` line only works if it runs *after* `compinit`. Placed before it, every shell start prints `_rg:341: command not found: _arguments` and `rg` gets no completion (observed in scratch). That is the `(( ! $+functions[compdef] ))` arm at `crates/core/flags/complete/rg.zsh:441` running `_rg` outside the completion system.

Suggested wording: after the `fpath` snippet, "This must come before `compinit` is called"; after the `source` snippet, "This must come after `compinit` is called".

#### Comment 2

**Optional:** `crates/core/flags/complete/rg.zsh:441` — `$funcstack[1] == _rg` identifies "autoloaded by the completion system" by name, so it is wrong whenever the name and the situation disagree. Two cases, both narrow:

- **Regression:** if the generated file is installed in `fpath` under any name other than `_rg` (the `#compdef rg` tag still binds it to `rg`), the first `<TAB>` now takes the `compdef _rg rg` arm and completes nothing; the second `<TAB>` works. On `main` the same install completes on the first `<TAB>`. Reproduced in scratch with the file installed as `_ripgrep`. The release archive, the Debian package (`Cargo.toml:114`) and `pkg/brew/ripgrep-bin.rb:21` all install it as `_rg`, so stock installs are unaffected.
- **Not fixed (same as `main`):** `cd ~/.zsh-complete && source _rg` still fails with `_arguments:comparguments:325: can only be called from completion function`, because `funcstack[1]` for a sourced file is the path as typed. `source ./_rg` and `source <(…)` work.

A name-independent test such as `(( $+compstate ))` ("am I inside a completion widget") handled both cases in scratch; see the sketch in comment 4. If the name check stays, say in the comment that it assumes the file is installed as `_rg`.

#### Comment 3

**Optional:** `FAQ.md:135` — the snippet introduced with "add the following to your `$HOME/.zshrc` file" starts with a `$ ` prompt. Pasted as written it fails: zsh reports `command not found: $` (checked in scratch) and the completions are never loaded. The `fpath=(…)` snippet seven lines above, also file content, correctly has no prompt. Drop the `$ `:

```zsh
source <(rg --generate complete-zsh)
```

#### Comment 4

**Consider:** `crates/core/flags/complete/rg.zsh:437-445` — the `(( ! $+functions[compdef] ))` arm is a fallback that serves two unrelated callers, and the comment explains neither. (Structure; no regression.)

It exists so that `ci/test-complete` can source the file with `_RG_COMPLETE_LIST_ARGS=1` and no completion system loaded (prior thread on this line). The same arm is what a user lands in when they source the script before `compinit`, where running `_rg` can only fail. And it makes the harness depend on `compdef` being *absent*: with `compinit` loaded in the harness shell, the scratch copy of `get_comp_args` printed 0 option specs instead of 341, which `ci/test-complete` would report as `Failed to get comp_args`.

Dispatching on the three situations explicitly removes the overlap. This sketch passed every case tried in scratch on zsh 5.8.1 (autoload from `fpath` under `_rg` and under another name, `source <(…)` after `compinit`, `source` before `compinit`, relative `source _rg`, and the `get_comp_args` harness with and without `compdef`). It has not been run through `ci/test-complete` itself or on the older zsh versions this file supports:

```zsh
# Loaded by the completion system (or by ci/test-complete): run the function.
# Sourced from an rc file: register it. See #2956 and #2957.
if (( $+compstate )) || [[ -n ${_RG_COMPLETE_LIST_ARGS-} ]]; then
  _rg "$@"
elif (( $+functions[compdef] )); then
  compdef _rg rg
else
  print -ru2 -- 'rg: zsh completions must be sourced after compinit has run'
  return 1
fi
```

At minimum, extend the comment to say that the no-`compdef` arm is there for `ci/test-complete`.

#### Comment 5

**Consider:** `crates/core/flags/complete/rg.zsh:441-445` — no automated check reaches the behaviour this PR adds. (Tests.)

`ci/test-complete` (run at `.github/workflows/ci.yml:182`) sources the file in a shell with no `compdef`, so it only ever takes the `(( ! $+functions[compdef] ))` arm; a scratch copy of its `get_comp_args` step printed byte-identical output for the `main` and head versions of the script. The `compdef _rg rg` arm and the `$funcstack[1] == _rg` test are covered only by the manual test plan in the PR description. By reading: removing the `funcstack` test would break the first `<TAB>` of every `fpath` install and CI would stay green.

Missing case: after `compinit`, `source <(rg --generate complete-zsh)` exits 0, prints nothing, and leaves `$_comps[rg] == _rg`. `ci/test-complete` already has a built `rg` and zsh, so this is a few lines there.

#### Comment 6

**Nit:** `FAQ.md:138-139` — "while this approach is easier to setup, is generally slower" is missing its subject, and the verb is "set up". Suggested: "Note though that while this approach is easier to set up, it is generally slower than the previous method, and will add more time to loading your shell prompt."

### Pre-existing versus introduced

- **Introduced by this change:** the first-`<TAB>` miss when the file is installed under a name other than `_rg` (comment 2, first bullet); the `$ ` prompt and the grammar slip in the new FAQ text (comments 3 and 6); the missing ordering note in the new FAQ text (comment 1).
- **Pre-existing, unchanged:** sourcing before `compinit` fails (on `main` it fails in every sourcing scenario; the head narrows that to this one); relative `source _rg` fails. No other pre-existing defects were found in the touched code.

### Verification

What I ran (scratch zsh 5.8.1 shells under the work directory, against a copy of the script with the `!ENCODINGS!` placeholder filled in, system `_rg` removed from `fpath`, global rc files disabled):

| Scenario | `main` | head |
| --- | --- | --- |
| `compinit`, then `source <(…)` | `_arguments:comparguments:325: can only be called from completion function`, rc 1, not registered | rc 0, no output, `_comps[rg]=_rg`; `rg --generate=complete-zs<TAB>` completes to `complete-zsh` |
| `compinit`, then `eval "$(…)"` | not run | rc 0, registered |
| File in `fpath` as `_rg`, then `compinit` | first `<TAB>` completes | first `<TAB>` completes |
| File in `fpath` as `_ripgrep`, then `compinit` | first `<TAB>` completes | first `<TAB>` beeps, second completes |
| `source <(…)` before `compinit` | not run | `_rg:341: command not found: _arguments`, no completion |
| Deferred `compdef` stub defined before `compinit` (plugin-manager style) | not run | rc 0, `compdef _rg rg` queued |
| `get_comp_args` step of `ci/test-complete`, reproduced | 341 lines | 341 lines, identical |

What I could not run:

- `ci/test-complete`, `cargo build` and `cargo test` are unavailable here (no built `rg`, no registry), so "tests pass" and "build succeeds" are unverified by me. The author's verification is the two-step manual test plan in the PR description; the packet records no CI result.
- **Condition-inversion experiment: not performed.** The skill asks for one added condition to be inverted and the suite run. The only suite that touches this file needs a built `rg`, and the task does not explicitly permit mutating a disposable copy of the repository, so no mutant was run. The statement in comment 5 about which arm CI reaches comes from reading `ci/test-complete` and from reproducing its `get_comp_args` step on the unmodified base and head scripts, not from a mutation run.

### Checklist

**Correctness**
- [x] Change matches spec/task requirements (issue #2956 scenario works after `compinit`)
- [ ] Edge cases handled — sourcing before `compinit` and non-`_rg` install names (comments 1, 2)
- [ ] Error paths handled — pre-`compinit` sourcing gives a cryptic error (comment 4)
- [ ] Tests cover the change adequately — new arms untested (comment 5)

**Readability**
- [x] Names are clear and consistent
- [x] Logic is straightforward
- [ ] No unnecessary complexity — the fallback arm serves two callers and its comment explains neither (comment 4)

**Architecture**
- [x] Follows existing patterns (the conditional adopts the form suggested in the prior review thread)
- [x] No unnecessary coupling or dependencies — apart from the name coupling in comment 2
- [x] Appropriate abstraction level
- [x] Refactors reduce complexity rather than relocate it (not a refactor)
- [x] No feature logic in shared modules; file stays within a healthy size (`rg.zsh` 645 lines; `FAQ.md` was already over 1000 lines of prose on `main`)

**Security**
- [x] No secrets in code
- [x] Input validated at boundaries (no new input; the generated script is a compile-time constant)
- [x] No injection vulnerabilities (`source <(rg …)` trusts the `rg` on `PATH` exactly as running `rg` does)
- [x] Auth checks in place (not applicable)
- [x] External data sources treated as untrusted (none added)

**Performance**
- [x] No N+1 patterns
- [x] No unbounded operations
- [x] Pagination on list endpoints (not applicable)

The `source` method runs `rg` once per shell start; the FAQ says so. The new conditional is evaluated once per load.

**Verification**
- [ ] Tests pass — not run (unavailable)
- [ ] Build succeeds — not run (unavailable)
- [x] Manual verification done — scratch probes above

**Dead code:** none introduced. No dependency changes.

### Verdict
- [x] **Approve** — Ready to merge
- [ ] **Request changes** — Issues must be addressed
