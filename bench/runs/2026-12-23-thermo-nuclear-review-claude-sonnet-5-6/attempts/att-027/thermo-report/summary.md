# Thermo-nuclear review: mui/base-ui#5460

Range `30b8ea200..14d39e5d1`. There are four findings. The first is the one I would fix before relying on this change.

I compared base and head with scratch jsdom tests, using a copy of the source with `FieldControl.tsx` reverted for the base side. The existing field, input, form, combobox and number-field tests pass on head (1672 passed, 77 skipped). No browser tests were run. The clone was not modified.

## P1: A custom `Input` inside Combobox or NumberField now validates its display text over the real value

`packages/react/src/field/control/FieldControl.tsx`, lines 105-115

`Field.Control` (and so `Input`) now runs `clearErrors`, `setDirty`, `setFilled` and `validation.change(serializedValue)` whenever its `value` prop changes. When it is used as `<Combobox.Input render={<Input />}>` or `<NumberField.Input render={<Input />}>` inside a `Field.Root`, that prop is the parent's display text, not the field's value. `ComboboxInput` only isolates the Field context when it sits inside a popup, so the inline form reaches the real field. On an external value change, the text syncs in a later commit than the value. The `Input`'s validation therefore runs last and wins.

Results with `validationMode="onChange"` and the value set from code:

| Setup | Base `validate` calls | Head `validate` calls | Head result |
| --- | --- | --- | --- |
| Controlled single Combobox, items `{value,label}`, validator requires an object | `[item]` | `[item, "France"]` | field is `data-invalid` with a valid selection |
| Controlled NumberField set to `1000`, validator requires a number | `[1000]` | `[1000, "1,000"]` | field is `data-invalid` |

The same Combobox with a plain `<input>` stays valid on head.

User interaction is affected too, though the final verdict was right with my synchronous validators. Clicking `NumberField.Increment` now calls `validate("6")` and then `validate(6)`, where base called only `validate(6)`. A validator that does `value.toFixed()` would throw on the first call. `OTPField.Input render={<Input />}` also gets an extra call per slot (`"1","2","3","4","1234"` instead of `"1234"`).

Composing `Input` this way is exercised by the repo's own Combobox tests. The value-change sync should not run when another component owns the field value.

## P2: A remounted control with `value=""` keeps the previous control's `data-filled`

`packages/react/src/field/control/FieldControl.tsx`, lines 99-103

The removed layout effect called `setFilled(false)` on mount when `valueProp === ''`. The new mount effect can only set `true`, and `useValueChanged` does not fire on mount. `filled` lives in `Field.Root`, so it survives a control being swapped or remounted.

Reproduced with `<Field.Control key={step} value={step === 0 ? 'abc' : ''} />`: after switching `step`, base removes `data-filled` and head keeps it while the input is empty. Anything styled on `data-filled`, such as a floating label, stays in the filled position. The new test "does not set filled state on mount for an empty controlled value" covers only the first mount, where `filled` is already `false`.

## P3: A checkbox or radio `Field.Control` with a `value` no longer validates or clears errors

`packages/react/src/field/control/FieldControl.tsx`, lines 142-146

Any defined `value` prop now counts as controlled, and `onChange` returns early to wait for the prop to change. On `type="checkbox"` and `type="radio"`, `value` is a fixed submission token and clicking changes `checked` instead. The prop never changes, so neither path runs.

Reproduced with `<Field.Control type="checkbox" value="yes" required />` under `validationMode="onChange"` and `<Form errors={{ agree: 'Server error' }}>`. Clicking it on base calls `validate` once and clears the error. On head, `validate` is not called and "Server error" stays. Radio behaves the same way. Keeping the event-driven path for checkable input types would avoid this.

## P3: Setting a value from code now clears server errors, although the PR says it does not

`packages/react/src/field/control/FieldControl.tsx`, line 110

The PR body's "Open question" says "This PR does not [call `clearErrors(name)`], so a programmatic change clears a server error on a Switch but not on an Input." The code does call it.

Reproduced: show `errors={{ pw: 'Wrong password' }}`, then call `setValue('')` in a later commit. Base keeps the error and head removes it. A submit handler that sets the server errors and then clears the password after another `await` would hide the message it just showed. If both updates land in the same batch, the error survives on both base and head.

This matches the sibling controls, so it may well be the behaviour you want. If so, only the description is wrong.

## Questions

- The PR body says a `processedValueRef` stops the controlled echo from validating the same keystroke twice. No such ref exists on head. The code returns early from `onChange` for controlled inputs instead. Is the description from an earlier revision?
- The PR body also says a control that unmounts or becomes disabled while focused no longer latches `data-focused`. Nothing in this diff touches that path: `setFocused(false)` in `FieldControl.tsx` is still only called from `onBlur`. Was that change dropped from the commit?
