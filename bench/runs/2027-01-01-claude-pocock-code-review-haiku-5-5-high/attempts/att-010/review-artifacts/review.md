## Review scope

Range `main...review-head` (fixed point `main` = 30b8ea2004, head 14d39e5d1, one commit `[field] Sync controlled value changes with field state`). Two files changed: `packages/react/src/field/control/FieldControl.tsx` and `packages/react/src/field/control/FieldControl.test.tsx`. No untracked files.

Spec source: the pull-request body (no originating issue). Standards sources: `CONTRIBUTING.md`, `AGENTS.md`, `CLAUDE.md`, plus the Fowler smell baseline.

## Standards

No hard documented-standard violations found. The diff was checked against the AGENTS.md and CONTRIBUTING.md rules on `useIsoLayoutEffect`, `useStableCallback`, owner utilities, no `as any`, Vitest-only matchers, no `flushMicrotasks` after `render`, no multi-assert `waitFor`, no new error messages, no public prop or JSDoc changes, and the `[scope] Imperative summary` commit format. All pass.

Judgement items:

- [judgement] packages/react/src/field/control/FieldControl.tsx:105-115 and 149-155 — Duplicated dirty/filled/validate sequence between the value-change effect and `onChange` — `setDirty(x !== (validityData.initialValue ?? ''))`, `setFilled(x !== '')`, `clearErrors(name)`, `validation.change(x)` appear in both `useValueChanged(serializedValue, () => {...})` (lines 110–114) and the uncontrolled branch of `onChange` (lines 149–150, 154–155) — AGENTS.md › Code guidelines: "Avoid duplicating logic where necessary" · Duplicated Code — The two copies already diverge in ordering (effect calls `clearErrors` first, `onChange` sets dirty/filled first), so a future fix to one path may miss the other. — Extract one `syncValue(nextValue)` closure (dirty, filled, clearErrors, validation.change) and call it from both sites. Keep the `defaultPrevented`/`isCanceled` guard at the `onChange` call site, since only the uncontrolled path needs it.

- [judgement] packages/react/src/field/control/FieldControl.test.tsx:26-28 and 58-60 — Duplicated render-counting test harness — `render={(props) => { renderCountRef.current += 1; return <input {...props} />; }}` is repeated verbatim in the uncontrolled and controlled render-count tests — Duplicated Code — A later change to the counting approach has to be made twice. — Hoist a small helper (for example `countedInput(renderCountRef)` returning the render function) at the top of the `describe` block and use it in both tests.

## Spec

- [(a) missing] packages/react/src/field/control/FieldControl.tsx:119-123 (focus effect; onFocus/onBlur at 158-163) — A control that unmounts or becomes disabled while focused no longer latches `data-focused` — spec: "A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path." — The diff never clears focus on unmount or when `disabled` becomes true. The only `setFocused` calls are autoFocus (121), onFocus (159) and onBlur (163), and the test diff has no focus case. — Add a layout effect that calls `setFocused(false)` when `disabled` becomes true and another that calls it on unmount, plus a test that unmounts and disables a focused control and asserts `data-focused` is absent.

- [(c) implemented-wrong] packages/react/src/field/control/FieldControl.tsx:144-146 and 105-115 — `details.cancel()` is not honored for controlled fields — spec: "`details.cancel()` in `onValueChange` now stops the internal handling. It was ignored." — `isCanceled` is read only in the uncontrolled branch (153). For controlled fields the change handler returns early, and the echo path in `useValueChanged` runs `clearErrors`, `setDirty`, `setFilled` and `validation.change` without knowing about the cancel. Failure case: `onValueChange={(v, d) => { d.cancel(); setValue(v); }}` with `validationMode="onChange"` and a `validate` function. Validation runs and errors clear even though the change was canceled. The existing cancel test only covers the uncontrolled path. — Record the canceled value in a ref inside `onChange` (for example `canceledValueRef.current = details.isCanceled ? inputValue : undefined`) and skip the internal handling in the `useValueChanged` callback when the incoming `serializedValue` matches it. Add a controlled cancel test.

- [(c) implemented-wrong] packages/react/src/field/control/FieldControl.tsx:142-146 — The `processedValueRef` guard the spec names is absent, and the controlled change handler does a different job — spec: "`processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice." — There is no `processedValueRef`. Instead the controlled branch returns before `setDirty`, `setFilled`, `clearErrors` and `validation.change`, so all validation for controlled fields moves to the echo. The double-validation goal is met, but a keystroke that the consumer ignores is never marked dirty or validated, and the echo-only path is a design change from the spec's description. The author should confirm this is intended and update the spec or the comment. Severity is low. — If the spec's design is wanted, add a `processedValueRef` set in `onChange` and skip the echo when it matches; otherwise document the echo-only design in the code comment at line 142.

- (b) scope creep: none found. The test-file changes (render-count test rewritten around a render prop, mount `data-filled` tests) are test-only and add no unrequested behavior.

Note on the open question (not a finding): the diff already calls `clearErrors(name)` on programmatic changes (FieldControl.tsx:110, alongside 154 for user changes). The PR body's statement that "This PR does not" call it is therefore inconsistent with this diff, so the question should be re-checked against the actual code.

## Summary

- Standards: 2 findings (0 hard, 2 judgement). Worst: duplicated dirty/filled/validate sequence between the value-change effect and `onChange` (judgement).
- Spec: 3 findings (1 missing, 2 implemented-wrong, 0 scope creep). Worst: the `data-focused` reset for unmount/disable is not implemented anywhere in the diff.
