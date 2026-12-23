# Thermo-nuclear review: `mui/base-ui#5460` (`30b8ea200..14d39e5d1`)

The new controlled-value sync in `Field.Control` fixes the plain controlled input, but I found four regressions. Each one was reproduced with a jsdom probe on both head and the merge-base. The most serious affects `Combobox` and `NumberField` when their input is rendered as `<Input />`.

## Findings

### [High] Composed inputs validate the input text in place of the component's value

**Where:** `packages/react/src/field/control/FieldControl.tsx:105-115`

`<Combobox.Input render={<Input />} />` is a composition the repository tests (`ComboboxRoot.test.tsx`). In it, `Input` is `Field.Control`, and it receives the combobox's input text as a controlled `value`. The same applies to `NumberField.Input` (formatted string), `Autocomplete.Input` and `OTPField.Input` (one character per slot). Outside a popup, these share the Field context with their root.

The new `useValueChanged` therefore calls `clearErrors`, `setDirty`, `setFilled` and `validation.change` with the input text, alongside the root, which does the same with the real value. When the root updates the input text in a follow-up layout effect, the `Field.Control` call runs last and wins.

Probe results, `validationMode="onChange"`:

| Scenario | Head: `validate` arguments | Base: `validate` arguments |
| --- | --- | --- |
| Single combobox, selection set from code | `{value:'fr',…}`, then `"France"` | `{value:'fr',…}` |
| Single combobox, selection reset to `null` from code | `null`, then `""` | `null` |
| `NumberField` value set to 5000 from code | `5000`, then `"5,000"` | `5000` |
| Single combobox, option clicked | `"France"`, then the object | the object |
| Multiple combobox, option clicked after typing | `""`, then the array | the array |
| `NumberField` increment | `"2"`, then `2` | `2` |
| `OTPField`, `"123"` entered | `"1"`, `"2"`, `"3"`, `"123"` | `"123"`, `"123"` |

- **Wrong final state:** in the first and third rows, a validator that expects an object or a number rejects the string, and the valid field ends up with `data-invalid`. On base it stays valid in both. The same path runs for any programmatic selection, such as a form-library reset or async-loaded data.
- **Wrong argument type:** in the click, increment and OTP cases the root's call wins, but `validate` is still called with a type it never received from these interactions before. A validator written for the array (for example `v.map(...)`) would throw on `""`. An async server check, such as OTP verification, would be sent single characters.
- **Duplicate calls:** a programmatic `Autocomplete` change now calls `validate` twice (`"zz"`, `"zz"`), against once on base.

`Field.Control` should sync from `value` only when it owns the field's value, not when another control renders it.

### [Medium] A programmatic change discards the blur validation result and marks the field valid

**Where:** `packages/react/src/field/control/FieldControl.tsx:105-115` (the `validation.change` call at line 114)

In `onBlur` mode, and in `onSubmit` mode before a submit attempt, `validation.change` calls `commit(value, true)`. That path never calls `validate`:

- If the field is already invalid and the error is not `valueMissing`, it publishes "all valid".
- Otherwise it returns, after bumping the commit id, which cancels any pending async validation.

Previously only user edits reached this path for `Field.Control`. Now code-driven changes do, including normalization on blur.

I reproduced this with `validationMode="onBlur"`, an initial value of `"ab "`, a validator requiring length 5 or more, and `onBlur={() => setValue(v => v.trim())}`:

- **Base:** after blur the field shows "too short" and `data-invalid`.
- **Head, sync validator:** the error is published, then immediately erased by the effect. The field shows no error and is not invalid, although `"ab"` is too short.
- **Head, async validator:** the pending result is dropped, and nothing replaces it.

Trimming, upper-casing or formatting a value on blur is common. Submit still revalidates, but until then the UI reports an invalid value as fine. The description's aim of stopping a stale async result from publishing does not require clearing the current error or skipping validation of the new value.

### [Medium] Programmatic changes now clear `<Form>` errors, contrary to the description

**Where:** `packages/react/src/field/control/FieldControl.tsx:110`

The PR body's "Open question" says this PR does **not** call `clearErrors(name)`, so a programmatic change keeps a server error on an Input. The code does call it, so this behaviour change may ship without anyone having decided on it.

I reproduced it with an effect that clears a password after a server rejection: `useEffect(() => { if (errors.password) setPassword('') }, [errors])`.

- **Base:** "Wrong password" stays visible and the field stays invalid.
- **Head:** the error disappears as soon as it arrives, so the user sees an emptied field with no explanation.

Any later code-driven change behaves the same way, such as a server value normalized in an effect. Setting the errors and the new value in the same React batch is not affected; I checked that case and the error survives.

If matching the sibling controls is what you want, the description should say so. If not, remove the call from the programmatic path and keep it for user input, including controlled user input, which currently relies on this line.

### [Low] Remounting a controlled control with `''` leaves the field marked filled

**Where:** `packages/react/src/field/control/FieldControl.tsx:99-103`

The old mount effect called `setFilled(false)` when `value === ''`. The new one only ever sets `true`, and `useValueChanged` does not fire on mount.

`filled` lives on `Field.Root`, so it outlives the control. With `<Field.Control key={k} value={value} />`, a handler that does `setValue(''); setK(1)` leaves `data-filled` on the root even though the input is empty. Base removes it. The same applies when one `Field.Control` is swapped for another under the same root. Styling and floating labels that depend on `data-filled` stay wrong until the next value change.

## Questions

### Is the focus fix missing from this commit?

The PR body says a control that unmounts or becomes disabled while focused "no longer latches `data-focused`". Neither the diff nor the new tests contain anything for this. In jsdom, head and base behave identically: `data-focused` stays set in both cases. jsdom does not reproduce browser blur behaviour on disable, so this shows only that the PR changes nothing here.

## Checks run

- The existing `field`, `input`, `form`, `combobox`, `autocomplete`, `number-field`, `otp-field` and `toolbar` tests pass on head in jsdom: 2072 passed, 100 skipped. None of them catches the cases above.
- No browser tests were run.
- On submit, `validate` now receives `"5"` rather than `5` for `value={5}`. I did not count this as a finding, because change-time validation already passed strings and the serialization is deliberate.
- I found no security, feature-gate or developer-workflow issues in the diff.
