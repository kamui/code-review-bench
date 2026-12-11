# Thermo Nuclear Review — `BurntSushi/ripgrep#2957`

Audited range: `79cbe89deb1151e703f4d91b19af9cdcc128b765..855bfa6cdae4f4fe8762f892fc4957635397083e` (`main...review-head`).

Changed files reviewed:
- `crates/core/flags/complete/rg.zsh` (+9 / -1)
- `FAQ.md` (+20 / -3)

Security / feature-gate / autoload compatibility check:
- Standard `fpath` + `compinit` autoloading (`autoload -Uz _rg`) continues to work because `$funcstack[1]` is `_rg` during the first autoloaded invocation inside `_main_complete`, which redefines `_rg` and runs `_rg "$@"`, preserving return status.
- No command injection, privilege escalation, or feature-gate leaks were introduced.

---

## Findings

### 1. Sourcing before/without `compinit` misroutes into `_rg "$@"` and `_RG_COMPLETE_LIST_ARGS` regresses when `compdef` is defined

- **Priority:** Medium
- **File:** `crates/core/flags/complete/rg.zsh`, lines 441–445
- **Evidence:**
  Lines 441–445 replace the unconditional `_rg "$@"` call with:
  ```zsh
  if [[ $funcstack[1] == _rg ]] || (( ! $+functions[compdef] )); then
    _rg "$@"
  else
    compdef _rg rg
  fi
  ```
  The `|| (( ! $+functions[compdef] ))` branch was added as an indirect proxy for `ci/test-complete` (lines 8–17), which runs `( _RG_COMPLETE_LIST_ARGS=1 source $1 )` without calling `compinit`, while `crates/core/flags/complete/rg.zsh` already defines `_RG_COMPLETE_LIST_ARGS` (lines 30 and 347–350) as its explicit test-mode switch.
- **Failure / Breakage:**
  1. **Broken startup when sourced before or without `compinit`:** If a user adds `source <(rg --generate complete-zsh)` to `~/.zshrc` before `compinit` runs (or in a shell where `compinit` has never been initialized, such as a default macOS zsh setup), `$+functions[compdef]` is `0`. Line 441 therefore evaluates to true and executes `_rg "$@"` outside a completion widget. With `$_RG_COMPLETE_LIST_ARGS` unset, execution reaches line 356 (`_arguments -C -s -S : $args && ret=0`) and fails on every shell startup with `_rg:341: command not found: _arguments` (or `_arguments:comparguments:327: can only be called from completion function` if `_arguments` is autoloaded, or `_rg:1: curcontext: parameter not set` if `setopt NO_UNSET` is active at line 16). Moreover, `compdef _rg rg` is never called, so ripgrep completions remain unregistered even if `compinit` runs later in `~/.zshrc`.
  2. **Regression in `_RG_COMPLETE_LIST_ARGS` / `ci/test-complete` when `compdef` exists:** `ci/test-complete` uses `#!/usr/bin/env zsh` (without `-f`, so `/etc/zshenv` and `~/.zshenv` are sourced) and passes `crates/core/flags/complete/rg.zsh` to `source $1`, making `$funcstack[1]` equal to `.../rg.zsh` rather than `_rg`. Previously `_rg "$@"` ran unconditionally; now, if `compdef` is defined in `.zshenv` or when a developer runs `_RG_COMPLETE_LIST_ARGS=1 source crates/core/flags/complete/rg.zsh` interactively, both clauses on line 441 evaluate to false, `compdef _rg rg` runs instead of `_rg "$@"`, stdout is empty, and `ci/test-complete` fails at lines 69–72 with `Failed to get comp_args`.
- **Remediation:** Gate the non-autoload `_rg "$@"` invocation directly on the test-mode variable (e.g., `[[ $funcstack[1] == _rg || ${_RG_COMPLETE_LIST_ARGS-} == (1|t*|y*) ]]`) instead of `(( ! $+functions[compdef] ))`, and in the `else` branch call `compdef _rg rg` (or explicitly warn that `compinit` must be run before sourcing when `compdef` is unavailable).

### 2. Documented `.zshrc` line includes a leading `$ ` prompt, causing `command not found: $`

- **Priority:** Low
- **File:** `FAQ.md`, lines 131–136
- **Evidence:**
  Lines 131–136 state:
  ````markdown
  Or if you'd prefer to load and generate completions at the same time, you can
  add the following to your `$HOME/.zshrc` file:

  ```zsh
  $ source <(rg --generate complete-zsh)
  ```
  ````
  Unlike the `.zshrc` snippet directly above it at line 128 (`fpath=($HOME/.zsh-complete $fpath)`), line 135 retains a leading `$ ` shell prompt.
- **Failure / Breakage:**
  Users who follow the instruction literally and copy `$ source <(rg --generate complete-zsh)` into `$HOME/.zshrc` hit `zsh: command not found: $` on every new shell startup and ripgrep completions fail to load.

### 3. Newly documented `.zshrc` instructions omit `compinit` and their opposing ordering requirements

- **Priority:** Low
- **File:** `FAQ.md`, lines 124–136
- **Evidence:**
  Lines 124–129 instruct adding `fpath=($HOME/.zsh-complete $fpath)` to `$HOME/.zshrc`, and lines 131–136 instruct adding `source <(rg --generate complete-zsh)` to `$HOME/.zshrc`. Neither mentions `autoload -Uz compinit && compinit` or where each line must be placed relative to `compinit`.
- **Failure / Breakage:**
  Both methods fail silently or with errors if placed in the wrong order or used without `compinit`:
  - `fpath=($HOME/.zsh-complete $fpath)` must appear **before** `compinit` runs; appending it to the end of `~/.zshrc` (after `compinit` or a framework such as Oh My Zsh) prevents zsh from discovering `_rg`.
  - `source <(rg --generate complete-zsh)` must appear **after** `compinit` runs so `compdef` is defined; placing it before `compinit` (or without `compinit`) hits the `(( ! $+functions[compdef] ))` fallback in `crates/core/flags/complete/rg.zsh:441`, producing `_rg:341: command not found: _arguments` and leaving completions unregistered.

### 4. `$funcstack[1] == _rg` false-positives on `source _rg` and line 441 fails under `setopt KSH_ARRAYS`

- **Priority:** Low
- **File:** `crates/core/flags/complete/rg.zsh`, lines 441–445
- **Evidence:**
  Line 441 checks `if [[ $funcstack[1] == _rg ]] || (( ! $+functions[compdef] )); then` at top level without guarding shell options or distinguishing autoloading from sourcing.
- **Failure / Breakage:**
  1. **`source _rg` from the containing directory:** In zsh, `source _rg` resolves `./_rg` and pushes the literal argument `_rg` onto `funcstack`, so `$funcstack[1] == _rg` evaluates to true even though the file is being sourced (`$zsh_eval_context[-1]` is `file`, not `shfunc`). Line 441 then calls `_rg "$@"` instead of `compdef _rg rg`, reproducing `_arguments:comparguments:327: can only be called from completion function` even when `compinit` has already been run.
  2. **`setopt KSH_ARRAYS` in `.zshrc`:** Unlike autoloaded execution inside `_main_complete` (which enforces `NO_ksharrays` via `$_comp_options`), dynamically sourcing `rg.zsh` runs line 441 under the caller's `.zshrc` options. With `KSH_ARRAYS` enabled, unbraced `$+functions[compdef]` expands `$+functions` (`1`) followed by literal `[compdef]`, causing `(( ! 1[compdef] ))` to abort with `bad math expression: operator expected at '[compdef]'`.
