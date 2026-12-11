# Thermo Nuclear Review — `BurntSushi/ripgrep#2957`

Audited range: `79cbe89deb1151e703f4d91b19af9cdcc128b765..855bfa6cdae4f4fe8762f892fc4957635397083e` (`main...review-head`)
Changed files: `crates/core/flags/complete/rg.zsh`, `FAQ.md`

## Findings

### 1. Dynamic sourcing before/without `compinit` invokes `_rg "$@"` and crashes shell startup, and `_RG_COMPLETE_LIST_ARGS` breaks when `compdef` is defined

- **Priority:** Medium
- **Location:** `crates/core/flags/complete/rg.zsh:441-445`
- **Evidence:** The new dispatch block checks:
  ```zsh
  if [[ $funcstack[1] == _rg ]] || (( ! $+functions[compdef] )); then
    _rg "$@"
  else
    compdef _rg rg
  fi
  ```
  The `|| (( ! $+functions[compdef] ))` fallback was added so `ci/test-complete:16` (`( _RG_COMPLETE_LIST_ARGS=1 source $1 )`) still executes `_rg "$@"` when `compinit` has not been loaded. However, this conflates test-list mode (`$_RG_COMPLETE_LIST_ARGS`) with the absence of `compdef`.
- **Failure / Break:**
  1. Whenever a user adds `source <(rg --generate complete-zsh)` (or `eval "$(rg --generate complete-zsh)"`) to `$HOME/.zshrc` **before** `compinit` runs (for example, above `autoload -Uz compinit && compinit` or above a framework like Oh My Zsh) or in a zsh session where `compinit` is never called (such as a default macOS zsh setup), `$funcstack[1]` is not `_rg` (it is `/dev/fd/...` or empty) and `$+functions[compdef]` is `0`. `(( ! $+functions[compdef] ))` therefore evaluates to true and executes `_rg "$@"` directly outside the completion system. Because `$_RG_COMPLETE_LIST_ARGS` is unset, `_rg` does not early-return at lines 347-350; instead, line 33 invokes `zstyle` (failing with `_rg:33: command not found: zstyle` if `zsh/zutil` is not loaded) and line 356 unconditionally invokes `_arguments -C -s -S : $args` (failing with `_rg:356: command not found: _arguments` because `compinit` has not autoloaded `_arguments`, or `_arguments:comparguments:327: can only be called from completion function` if `_arguments` was loaded separately). `_rg` then returns non-zero (`1`), and under `setopt no_unset` fails even earlier at line 16 (`curcontext: parameter not set`), while `compdef _rg rg` is never run so completions are not registered.
  2. Conversely, because `ci/test-complete` starts with `#!/usr/bin/env zsh` (without `-f`), zsh reads `/etc/zshenv` and `~/.zshenv`. If `compdef` is defined there—or if a developer runs `_RG_COMPLETE_LIST_ARGS=1 source crates/core/flags/complete/rg.zsh` from an interactive zsh session after `compinit`—`$funcstack[1]` is the script path (not `_rg`) while `$+functions[compdef]` is `1`, so line 441 enters the `else` branch (`compdef _rg rg`), produces empty output, and causes `ci/test-complete` to fail with `Failed to get comp_args` (a regression from the pre-PR script, which always executed `_rg "$@"`).
- **Recommended fix:** Check `$_RG_COMPLETE_LIST_ARGS` explicitly (matching lines 30 and 347) instead of `(( ! $+functions[compdef] ))`—e.g. `if [[ $funcstack[1] == _rg || $_RG_COMPLETE_LIST_ARGS == (1|t*|y*) ]]; then _rg "$@"; elif (( $+functions[compdef] )); then compdef _rg rg; fi` (or call `compdef _rg rg` in `else` so missing `compinit` surfaces clearly as `command not found: compdef`).

---

### 2. Stray `$ ` shell prompt in `.zshrc` dynamic-sourcing snippet breaks shell startup when copied verbatim

- **Priority:** Low
- **Location:** `FAQ.md:131-136`
- **Evidence:** Lines 131-136 instruct users to add the snippet directly to their `$HOME/.zshrc` file:
  ```markdown
  Or if you'd prefer to load and generate completions at the same time, you can
  add the following to your `$HOME/.zshrc` file:

  ```zsh
  $ source <(rg --generate complete-zsh)
  ```
  ```
  By contrast, the `fpath` `.zshrc` snippet immediately above on line 128 (`fpath=($HOME/.zsh-complete $fpath)`) omits the `$ ` prompt.
- **Failure / Break:** Users who copy and paste line 135 into `$HOME/.zshrc` as instructed put a literal `$` command into `.zshrc`, causing `zsh: command not found: $` on every interactive shell startup and failing to load ripgrep completions.

---

### 3. Zsh FAQ instructions omit `compinit` and the opposite ordering required by the two methods

- **Priority:** Low
- **Location:** `FAQ.md:124-136`
- **Evidence:** Lines 124-129 tell users to add `fpath=($HOME/.zsh-complete $fpath)` to `$HOME/.zshrc`, and lines 131-136 tell users to add `source <(rg --generate complete-zsh)` to `$HOME/.zshrc`. Neither section mentions `autoload -Uz compinit && compinit` or where each line must be placed relative to `compinit`.
- **Failure / Break:**
  - `fpath=($HOME/.zsh-complete $fpath)` only works if `compinit` is invoked **after** `fpath` is modified. If a user appends it to the end of `.zshrc` after an existing `compinit` (or Oh My Zsh) or has no `compinit` call, `_rg` is silently never loaded.
  - `source <(rg --generate complete-zsh)` only works if `compinit` has **already** run beforehand so `compdef` exists. Placing it before `compinit` (or without `compinit`) triggers Finding 1, causing `_rg` startup errors and leaving completions unregistered.

---

### 4. Top-level dispatch fails with a math syntax error under `setopt ksh_arrays` and misclassifies `source _rg` by basename as autoloading

- **Priority:** Low
- **Location:** `crates/core/flags/complete/rg.zsh:441-445`
- **Evidence:** Line 441 uses unbraced subscripts (`$funcstack[1]` and `$+functions[compdef]`) and identifies autoloaded completion solely via `[[ $funcstack[1] == _rg ]]`:
  ```zsh
  if [[ $funcstack[1] == _rg ]] || (( ! $+functions[compdef] )); then
  ```
- **Failure / Break:**
  1. Unlike autoloaded execution inside `_main_complete` (which enforces `$_comp_options`, including `NO_ksharrays`), direct sourcing in `.zshrc` runs under the user's shell options. When `KSH_ARRAYS` is enabled, zsh requires braces around subscripts: `$funcstack[1]` expands `${funcstack[0]}[1]` (never matching `_rg`), and `$+functions[compdef]` expands `$+functions` (`1`) followed by literal `[compdef]`, turning `(( ! $+functions[compdef] ))` into `(( ! 1[compdef] ))`. Zsh aborts with a math syntax error (`bad math expression: operator expected at '[compdef]'`) before `compdef _rg rg` runs.
  2. In zsh, `source` pushes its filename argument onto `$funcstack`. If a user saves the generated file as `_rg` and sources it by basename from its directory (`cd "$HOME/.zsh-complete" && source _rg`), `$funcstack[1]` is `_rg`, matching `[[ $funcstack[1] == _rg ]]` and invoking `_rg "$@"` (which fails with `_arguments:comparguments:327: can only be called from completion function`) instead of registering `compdef _rg rg`. Checking `zsh_eval_context` (e.g., `loadautofunc`) distinguishes autoloaded function execution from `source _rg`.

## Summary of Checked Non-Issues

- **Existing `fpath` + `compinit` autoloading path:** Verified that when `compinit` registers `#compdef rg` with `autoload -Uz _rg`, `_main_complete` sets `$_comp_options` (`NO_ksharrays`, `extendedglob`, `unset`, `NO_aliases`) and invokes `_rg` with `$funcstack[1] == _rg`, so line 441 short-circuits to `_rg "$@"` on first invocation and subsequent invocations call the redefined `_rg` directly. No regression to the standard autoloading path.
- **Security:** No command injection, code execution, or privilege escalation paths introduced in `crates/core/flags/complete/rg.zsh` or `FAQ.md`.
- **Rust generator (`crates/core/flags/complete/zsh.rs`):** Only substitutes `!ENCODINGS!` at line 417; unaffected by the lines 437-445 change.
