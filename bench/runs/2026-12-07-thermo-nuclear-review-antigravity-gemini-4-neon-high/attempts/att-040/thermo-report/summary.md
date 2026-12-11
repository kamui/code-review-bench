# Thermo Nuclear Review — `BurntSushi/ripgrep#2957`

Scope: Committed diff `79cbe89deb1151e703f4d91b19af9cdcc128b765..855bfa6cdae4f4fe8762f892fc4957635397083e` (`FAQ.md` and `crates/core/flags/complete/rg.zsh`).

No security vulnerabilities, feature-gate leaks, or regressions to the existing `fpath` + `compinit` autoloading workflow were found. Four actionable correctness and documentation defects were identified in the added/modified lines.

## Findings

### 1. Sourcing without `compinit` loaded crashes by calling `_rg "$@"` (and makes `ci/test-complete` fail if `compdef` exists in the environment)

- **Priority:** Medium
- **File:** `crates/core/flags/complete/rg.zsh` (lines 441–445)
- **Evidence:** The PR replaces the unconditional `_rg "$@"` at the end of `crates/core/flags/complete/rg.zsh` with:
  ```zsh
  if [[ $funcstack[1] == _rg ]] || (( ! $+functions[compdef] )); then
    _rg "$@"
  else
    compdef _rg rg
  fi
  ```
  The `(( ! $+functions[compdef] ))` fallback conflates two unrelated states: being sourced by `ci/test-complete` (which sets `_RG_COMPLETE_LIST_ARGS=1` at `ci/test-complete:16` without running `compinit`) and being sourced by a user before `compinit` has loaded.
- **Failure / Breakage:**
  1. When a user places `source <(rg --generate complete-zsh)` (or `eval "$(rg --generate complete-zsh)"`) in `~/.zshrc` before `compinit` runs — or in a shell where `compinit` is never called (such as a default macOS zsh setup) — `$funcstack[1]` is the process-substitution path (or `(eval)`) and `$+functions[compdef]` is `0`. The condition `(( ! $+functions[compdef] ))` therefore evaluates to true and executes `_rg "$@"` outside a completion context. Because `$_RG_COMPLETE_LIST_ARGS` is unset, `_rg` does not return early at line 347 and proceeds to `_arguments -C -s -S : $args` at line 356, failing on every shell startup with `command not found: _arguments` (or failing immediately at line 16, `local curcontext=$curcontext`, with `curcontext: parameter not set` if `setopt NO_UNSET` is active). Even if `compinit` runs later in `~/.zshrc`, `compdef _rg rg` was never executed, so `rg` completions are not registered.
  2. Conversely, `ci/test-complete` runs under `#!/usr/bin/env zsh` (without `-f`, so `/etc/zshenv` and `~/.zshenv` are sourced) and executes `( _RG_COMPLETE_LIST_ARGS=1 source $1 )` at line 16. Previously, `rg.zsh` unconditionally invoked `_rg "$@"`. Now, if a developer's `.zshenv` defines `compdef`, `$funcstack[1]` is the file path (not `_rg`) and `$+functions[compdef]` is `1`, so `rg.zsh` takes the `else` branch (`compdef _rg rg`), prints nothing, and `ci/test-complete` fails at line 70 with `Failed to get comp_args`.
- **Remediation:** Gate `_rg "$@"` on autoloading or the existing test hook already checked at lines 30 and 347 (`[[ $funcstack[1] == _rg || $_RG_COMPLETE_LIST_ARGS == (1|t*|y*) ]]`), and use `elif (( ${+functions[compdef]} )); then compdef _rg rg` (optionally warning if `compdef` is unavailable).

### 2. Unbraced `$+functions[compdef]` causes a fatal math syntax error when sourced under `setopt KSH_ARRAYS`

- **Priority:** Low
- **File:** `crates/core/flags/complete/rg.zsh` (line 441)
- **Evidence:** Previously, `rg.zsh` was only executed inside zsh's completion system (`_main_complete`, which forces `NO_ksharrays` via `_comp_options`) or by `ci/test-complete` (which runs `emulate zsh`). With this PR, line 441 executes directly at source time in the user's `.zshrc`, where user shell options apply:
  ```zsh
  if [[ $funcstack[1] == _rg ]] || (( ! $+functions[compdef] )); then
  ```
- **Failure / Breakage:** Under `setopt KSH_ARRAYS`, zsh requires braces around array and associative-array subscripts (`${name[key]}`). Without braces, `$+functions[compdef]` expands `$+functions` (`1`) followed by the literal characters `[compdef]`, passing `! 1[compdef]` into the arithmetic evaluator `(( ... ))`. This aborts sourcing with `bad math expression: operator expected at '[compdef]'` and prevents `compdef _rg rg` from executing. Using braced `${+functions[compdef]}` works in both default zsh and `KSH_ARRAYS` modes (since `functions` is an associative array keyed by string).

### 3. `FAQ.md` includes a leading `$ ` prompt in the `.zshrc` snippet for dynamic sourcing

- **Priority:** Low
- **File:** `FAQ.md` (lines 131–136)
- **Evidence:** Lines 131–136 instruct users to add the following block directly to `$HOME/.zshrc`:
  ````markdown
  Or if you'd prefer to load and generate completions at the same time, you can
  add the following to your `$HOME/.zshrc` file:

  ```zsh
  $ source <(rg --generate complete-zsh)
  ```
  ````
  By contrast, the `fpath` snippet for `$HOME/.zshrc` immediately above (lines 124–129) omits the leading `$ ` shell prompt (`fpath=($HOME/.zsh-complete $fpath)`).
- **Failure / Breakage:** Copying the snippet verbatim into `$HOME/.zshrc` causes zsh to attempt to run a command named `$` on every shell startup (`zsh: command not found: $`) and fails to load completions. Remove the leading `$ `.

### 4. `FAQ.md` omits `compinit` and the opposite ordering requirements for the two zsh setup methods

- **Priority:** Low
- **File:** `FAQ.md` (lines 124–136)
- **Evidence:** Lines 124–136 present two `.zshrc` snippets — `fpath=($HOME/.zsh-complete $fpath)` (line 128) and `source <(rg --generate complete-zsh)` (line 135) — without mentioning `autoload -Uz compinit && compinit` or where each line must be placed relative to `compinit`.
- **Failure / Breakage:** The two methods have opposite ordering requirements with respect to `compinit`:
  - `fpath=($HOME/.zsh-complete $fpath)` must appear **before** `compinit` runs; appending it at the bottom of an existing `~/.zshrc` (after `compinit` or a framework such as Oh My Zsh) or using it without `compinit` silently fails to enable completions.
  - `source <(rg --generate complete-zsh)` must appear **after** `compinit` runs so `compdef` exists; placing it before `compinit` or without `compinit` fails to register completions and triggers the `rg.zsh:441–442` fallback (`_rg "$@"`), printing `command not found: _arguments` on every shell startup.
