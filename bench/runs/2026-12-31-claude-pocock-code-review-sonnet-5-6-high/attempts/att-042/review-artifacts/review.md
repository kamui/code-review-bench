# Code review: `main...review-head` (14d39e5d1, mui/base-ui#5460)

Spec source: the PR description (there is no originating issue). Standards sources: `CONTRIBUTING.md`, `.editorconfig`, the PR template and the smell baseline. `AGENTS.md` and `CLAUDE.md` were not used as standards. Line numbers refer to the head version.

## Standards

No documented-standard violations found. The external MUI contributing guide that `CONTRIBUTING.md` defers to was not checked.

#### S1. Possible Duplicated Code (judgement call, minor)
`packages/react/src/field/control/FieldControl.tsx:110-114` and `:149-155`

The new `useValueChanged` callback and the uncontrolled path in `onChange` both run the same steps: set dirty, set filled, clear errors, validate.

**Why it matters:** A later change to the dirty or filled rules could reach one path and miss the other. The comment saying dirty must be updated before `validation.change` appears on only one of them.

**Fix:** Extract small local helpers, keeping dirty/filled separate from clear-errors/validate, because the uncontrolled path skips only the latter when canceled. Leaving it is also reasonable: each copy is a few lines, and sibling controls write this sequence inline.

## Spec

The core fix works: numeric and array values clear `data-dirty`, a transformed value is validated after transformation, and stale async results are dropped. The existing `FieldControl` tests pass (26 passed, 1 skipped).

The description and the code disagree in three places (A1, B1, C3). The description may belong to a different revision; the packet does not settle that.

### Missing or partial requirements

#### A1. The `data-focused` fix is not in the diff (high, left unfixed)
`packages/react/src/field/control/FieldControl.tsx:163`

> "A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path."

`setFocused(false)` is still called only in `onBlur`. Nothing handles unmount or `disabled`, and no test covers either.

**Why it matters:** `data-focused` stays on `Field.Root` after unmounting a focused control, or after disabling the control or the root while it is focused. All three were run in jsdom and behave as on `main`.

**Fix:** Call `setFocused(false)` from a layout effect when `disabled` becomes true, and from its unmount cleanup if this control held focus. Add tests for both.

#### A2. `cancel()` stops only part of the internal handling (medium, partly unfixed)
`packages/react/src/field/control/FieldControl.tsx:149-153`

> "`details.cancel()` in `onValueChange` now stops the internal handling. It was ignored."

`setDirty` and `setFilled` run before `details.isCanceled` is checked.

**Why it matters:** On an uncontrolled control with `onValueChange={(v, d) => d.cancel()}`, typing `a` still sets `data-filled` and `data-dirty` (run). The new test only asserts that `validate` was not called.

**Fix:** Return on `details.isCanceled` before any state update, as Switch does. If dirty and filled are meant to follow the text left in the DOM, narrow the description instead.

### Behaviour not asked for

#### B1. Programmatic changes do clear server errors (high, introduced)
`packages/react/src/field/control/FieldControl.tsx:110`

> "The sibling controls also call `clearErrors(name)` when their value changes. This PR does not, so a programmatic change clears a server error on a Switch but not on an Input. I can align it either way."

The new callback calls `clearErrors(name)`, which contradicts this and settles the open question without saying so.

**Why it matters:** With `<Form errors={{ user: 'Server says no' }}>`, setting the controlled value from a button keeps the error on `main`. On head the error disappears and the field becomes `data-valid` (run on both).

**Fix:** Probably keep the code, since it matches the sibling controls, then update the description and add a test. If the description is what is intended, deleting line 110 is not enough: controlled typing would also stop clearing errors, because `onChange` returns early at line 144.

#### B2. `validate` now receives a string on submit for non-string values (low, introduced)
`packages/react/src/field/control/FieldControl.tsx`

> "The control now registers the serialized value, so the baseline and the comparison agree."

**Why it matters:** On submit, `value={5}` now passes `"5"` to `validate` (was `5`), and `['a','b']` passes `"a,b"` (was the array). A check such as `typeof v === 'number'` changes behaviour. The submit case was run on both; from reading only, `validityData.initialValue` in `Field.Validity` also becomes a string.

**Fix:** This follows from the requested mechanism and matches what change and blur already pass. Mention it in the description or changelog.

### Implemented, but wrong

#### C1. Clearing to `null` or `undefined` leaves stale field state (medium, introduced)
`packages/react/src/field/control/FieldControl.tsx:106-108` and `:144-146`

> "Programmatic changes left the field stale. Setting the value from code [...] updated the input text but not filled, dirty, or validity"

`onChange` returns early for controlled inputs, and the value callback then returns early when the new value is nullish.

**Why it matters:** Take `onValueChange={v => setValue(v === '' ? null : v)}` (or `undefined`), `validationMode="onChange"` and a required-style `validate`. Type `a`, then delete it. On head the field stays filled, dirty and valid, and `validate` never sees `''`. On `main` it is invalid and shows "Required" (run on both). React warns about these values, but `main` handled them.

**Fix:** Do not bail out in the callback; sync from `validation.inputRef.current?.value ?? ''` when the serialized value is `undefined`.

#### C2. `data-filled` sticks after a remount with an empty value (medium, introduced)
`packages/react/src/field/control/FieldControl.tsx:99-103`

> "Setting the value from code, such as a clear button or a form library reset, updated the input text but not filled, dirty, or validity"

The mount effect now only ever sets `true`. `main` also called `setFilled(false)` for `value=""`.

**Why it matters:** Render with `value="abc"`, unmount the control while the root stays, reset the value to `""`, then remount. The input is empty but `data-filled` remains (run; `main` clears it). The new instance starts at `""`, so `useValueChanged` does not fire.

**Fix:** On mount, call `setFilled(Boolean(validation.inputRef.current?.value))`.

#### C3. The described `processedValueRef` guard does not exist (low, description out of date)
`packages/react/src/field/control/FieldControl.tsx:142-146`

> "`processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice."

There is no `processedValueRef`. `onChange` instead skips all handling for controlled inputs.

**Why it matters:** One validation per keystroke still holds, but the description misstates how, and this early return contributes to C1.

**Fix:** Update the description.

## Summary

- **Standards:** 1 finding (a judgement call). Worst: S1, the duplicated state-sync steps, which is minor.
- **Spec:** 7 findings. Worst: A1, the claimed `data-focused` fix is missing (B1 is also rated high).
