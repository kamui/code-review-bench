## Standards

**Hard violations of a documented standard: none.** The findings below are all judgement calls.

**1. `FAQ.md:135`: shell prompt inside `.zshrc` content (judgement call, most significant)**
> `$ source <(rg --generate complete-zsh)`

- **Convention:** FAQ.md uses `$ ` for commands typed at a prompt. Text to put in a file has no prompt, as in the `fpath=(...)` block just above (line 128) and the PowerShell profile snippet (line 347). Line 132 says to add this line to `$HOME/.zshrc`. The convention is inferred from use, not written down.
- **Why it matters:** Pasted literally, it fails with `command not found: $`, and nothing is sourced.
- **Fix:** Drop the `$ `.

**2. `FAQ.md:138-139`: broken grammar (judgement call)**
> `Note though that while this approach is easier to setup, is generally slower`

- **Problem:** The main clause has no subject, and "setup" should be the verb "set up".
- **Fix:** "…while this approach is easier to set up, it is generally slower than…"

**3. `FAQ.md:118`: fence tag (judgement call, trivial)**
> ` ```zsh `

- **Problem:** The sibling bash, fish and PowerShell-generate blocks (lines 102, 110, 143) are untagged, and line 118 was untagged before this change. The FAQ does tag file content (` ```powershell `, line 347), so lines 127 and 134 have precedent.
- **Fix:** Optionally untag line 118 only.

**4. `crates/core/flags/complete/rg.zsh:437-441`: comment covers only half the condition (judgement call)**
> `# Don't run the completion function when being sourced by itself.`
> `if [[ $funcstack[1] == _rg ]] || (( ! $+functions[compdef] )); then`

- **Problem:** The function does run when sourced if `compdef` is undefined. `ci/test-complete` depends on that branch, because it sources the file with `_RG_COMPLETE_LIST_ARGS=1`. The comment mentions neither point, though this file otherwise explains its non-obvious logic.
- **Why it matters:** A maintainer could remove the `compdef` check as redundant and break CI.
- **Fix:** Add a line such as "If `compdef` isn't available (e.g., in ci/test-complete), call it directly."

**Checked, no finding**
- **`rg.zsh` conventions:** two-space indentation and the quoting rule are followed. The other conventions cover option specs, which are untouched.
- **`CHANGELOG.md`:** there is no entry for #2956, but `RELEASE-CHECKLIST.md` only says to update it "as appropriate" at release time.
- **Smell baseline:** none found. The two-branch `if` serves real callers.

## Spec

Spec source: issue #2956, plus the pull request's stated intent. The code fix works when `compinit` has already run; the FAQ instructions for it have gaps. Behaviour was checked in zsh 5.8.1 with a stub `rg` and any system `_rg` removed from `fpath`.

### (a) Missing or partial

**1. `crates/core/flags/complete/rg.zsh:441`, `FAQ.md:132-136`: sourcing before `compinit` still errors, and the requirement is undocumented**
- **Spec:** "Before this commit, you would get an error after step 1. After this commit, it should work as expected."
- **Problem:** When `compdef` is undefined, the guard falls through to `_rg "$@"`. This happens if the line comes before `compinit`, or if `compinit` is never run.
- **Observed:** `_rg:341: command not found: _arguments`, status 1, the same as on `main`. Running `compinit` afterwards does not recover: `_comps[rg]` stays empty and Tab does nothing.
- **Why it matters:** The error doesn't point to the cause, and neither the FAQ nor the script mentions the ordering. Requiring `compinit` is reasonable; leaving it unstated is the gap.
- **Fix:** Show `autoload -Uz compinit && compinit` before the `source` line. Optionally, call `_rg` in the no-`compdef` case only when `_RG_COMPLETE_LIST_ARGS` is set (the CI path), and otherwise print a clear message.

**2. `FAQ.md:124-129`: the "recommended" `fpath` instructions have the same ordering gap**
- **Spec (the workaround this documents):** "I can put `rg --generate=complete-zsh > /somewhere/in/fpath/_rg` and it works"
- **Problem:** The `fpath=` line must come *before* `compinit`, which the FAQ doesn't say.
- **Observed:** Placed after `compinit`, there was no error, `_comps[rg]` was empty and Tab did nothing. Placed before, it worked.
- **Why it matters:** Appending to an existing `.zshrc` is the natural reading, and it fails silently.
- **Fix:** State that the line goes before `compinit`.

### (b) Scope creep

None worth raising. The extra `fpath` guidance is closely related.

### (c) Looks implemented, but wrong

**3. `FAQ.md:135`: the documented `.zshrc` line fails when copied literally**
- **Spec:** "The way I load many completions is by sourcing them in my `.zshrc`"
- **Problem:** The FAQ says to "add the following to your `$HOME/.zshrc` file", then shows `$ source <(rg --generate complete-zsh)`, including the `$ ` prompt.
- **Observed:** With that line after `compinit`, startup printed `.zshrc:4: command not found: $`. `_comps[rg]` was empty and `rg --generate=complete-zs<TAB>` did nothing. Without the `$ `, it completed to `complete-zsh`.
- **Why it matters:** This is the only user documentation of the requested feature, and every shell start prints an error. The `fpath=` snippet at line 128 correctly has no prompt.
- **Fix:** Drop the `$ `.

**Checked and working**
- Sourcing after `compinit` returned status 0 and completed flags, types and encodings.
- The autoloaded `_rg` worked on the first Tab, as did autoloading and sourcing together.
- A CI-style direct source produced the same option list as `main`. `ci/test-complete` itself was not run, because it needs a built `rg`.

## Summary

Standards: 4 findings, all judgement calls; the worst is the `$ ` prompt in the `.zshrc` snippet (`FAQ.md:135`). Spec: 3 findings; the worst is that the same snippet fails when copied into `.zshrc` as instructed (`FAQ.md:135`).
