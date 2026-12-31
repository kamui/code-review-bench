# Code review: `main...review-head` (`14d39e5d1` [field] Sync controlled value changes with field state)

## Standards

No documented-standard violations, and one baseline smell (a judgement call).

Sources checked: `CONTRIBUTING.md`, `.github/PULL_REQUEST_TEMPLATE.md` and `.editorconfig`. `CONTRIBUTING.md` covers docs pages, demos, generated `types.md` files and namespaced type exports, none of which this diff touches. It defers to the `mui/material-ui` contributing guide, which isn't in the clone and wasn't checked. `AGENTS.md` and `CLAUDE.md` were left out under the review policy.

### S1. Possible Duplicated Code: the field-state sync sequence is written twice in one component

- **Location:** `packages/react/src/field/control/FieldControl.tsx:110-114` and `packages/react/src/field/control/FieldControl.tsx:148-156`
- **Type:** judgement call, low severity

New controlled path:

```tsx
clearErrors(name);
setDirty(serializedValue !== (validityData.initialValue ?? ''));
setFilled(serializedValue !== '');

validation.change(serializedValue);
```

Uncontrolled path in `onChange`, modified by this diff:

```tsx
// `validation.change` reads `markedDirtyRef`, so update dirty before validating.
setDirty(inputValue !== (validityData.initialValue ?? ''));
setFilled(inputValue !== '');

// Workaround for https://github.com/react/react/issues/9023
if (!event.nativeEvent.defaultPrevented && !details.isCanceled) {
  clearErrors(name);
  validation.change(inputValue);
}
```

**Why it matters:** both paths apply the same dirty and filled rules, so a later change to either rule must be made in both places or controlled and uncontrolled fields will drift apart. Both also need `setDirty` to run before `validation.change`, but only the `onChange` copy has the comment saying so.

**Mitigating context:** the new block matches how sibling controls use `useValueChanged` (`SwitchRoot.tsx:105`, `CheckboxRoot.tsx:210`, `RadioGroup.tsx:176`). The duplication comes from `FieldControl` also keeping an uncontrolled event path.

**Suggested fix:** extract the shared dirty/filled part and leave the gated part at each call site:

```tsx
// `validation.change` reads `markedDirtyRef`, so call this before validating.
function syncValueState(nextValue: string) {
  setDirty(nextValue !== (validityData.initialValue ?? ''));
  setFilled(nextValue !== '');
}
```

If both blocks stay inline, copy the ordering comment to the `useValueChanged` callback.

## Spec

Spec source: the pull-request body, which is the only statement of intent (there is no originating issue).

Seven findings: two missing or partial requirements (1, 2), two behaviours that contradict the spec or weren't asked for (3, 7), and three implementation problems (4, 5, 6). The existing `FieldControl.test.tsx` run finished with 26 passed and 1 skipped, so it catches none of these. Findings were confirmed with scratch jsdom tests unless marked otherwise. Statements about `main` come from reading its source.

### 1. The `data-focused` fix is not implemented

- **Category:** (a) missing
- **Location:** `packages/react/src/field/control/FieldControl.tsx:119-123`, `:158-163`
- **Spec:** "A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path."

**What the code does:** `setFocused(false)` is called only in `onBlur` (line 163). There is no unmount cleanup and no reaction to `disabled`. The diff only moves the autofocus effect, and no test covers this.

**Why it matters:** `Field.Root`, and any label or description styled from it, stays `data-focused` after the focused control unmounts or is disabled.

**Verified:** executed. `data-focused` remained both after unmounting a focused control and after disabling one.

**Suggested fix:** add a layout effect that calls `setFocused(false)` when `disabled` becomes true and on unmount, limited to the case where this control was the focused one. Add tests for both paths.

### 2. `details.cancel()` only partly stops internal handling (uncontrolled)

- **Category:** (a) partial
- **Location:** `packages/react/src/field/control/FieldControl.tsx:148-156`
- **Spec:** "`details.cancel()` in `onValueChange` now stops the internal handling. It was ignored."

**What the code does:** `details.isCanceled` guards only `clearErrors` and `validation.change`. `setDirty` and `setFilled` run before the check. Switch, for example, returns immediately when canceled (`SwitchRoot.tsx:195`).

**Why it matters:** a canceled change still sets `data-dirty` and `data-filled`. It also sets `markedDirtyRef`, which lets `valueMissing` errors show later. The new test only asserts that `validate` wasn't called, so it misses this.

**Verified:** executed. After cancel, the root has `data-filled` and `data-dirty`. The controlled path is fine when the consumer cancels and doesn't update state.

**Suggested fix:** return right after `onValueChange` if `details.isCanceled`. Cancel doesn't revert the DOM text of an uncontrolled input, so `filled` would then disagree with what is displayed. If the current behaviour is deliberate, the spec sentence should say cancel skips only validation and error clearing.

### 3. `clearErrors(name)` is called, but the spec says it isn't

- **Category:** (b) contradicts the spec
- **Location:** `packages/react/src/field/control/FieldControl.tsx:110`
- **Spec:** "The sibling controls also call `clearErrors(name)` when their value changes. This PR does not, so a programmatic change clears a server error on a Switch but not on an Input. I can align it either way."

**What the code does:** the `useValueChanged` callback calls `clearErrors(name)`, so Input already behaves like Switch.

**Why it matters:** a programmatic change removes a `<Form errors>` server error. The decision the author left open has already been made in code, and a reviewer relying on the description would be misled.

**Verified:** executed. With a stable `errors` object, changing `value` from `"a"` to `"b"` removed the server error, and Switch did the same.

**Suggested fix:** the code matches the siblings, so the spec looks out of date. Remove the open question and add a test. If the question is still open, remove line 110, but then restore `clearErrors` for user edits, because the controlled path has no other call.

### 4. Controlled fields go stale when clearing maps to `null` or `undefined`

- **Category:** (c) wrong implementation; regression from `main`
- **Location:** `packages/react/src/field/control/FieldControl.tsx:106-108` together with `:144-146`
- **Spec:** "Programmatic changes left the field stale. Setting the value from code … updated the input text but not filled, dirty, or validity, so a resolved error stayed visible and a pending async validator for the old value could still publish."

**What the code does:** `onChange` returns early for controlled inputs and relies on the prop sync. The prop sync returns early when `serializedValue === undefined`, which covers both `null` and `undefined`. If the new value is nullish, neither path runs.

**Why it matters:** this affects the common pattern `onValueChange={(v) => setValue(v === '' ? null : v)}`. When the user empties the input:

- `data-filled` stays set and `data-dirty` is not set.
- The server error stays visible.
- `required` and `validate` don't run in `onChange` mode.
- A pending async validator for the old text still publishes its error, which is the bug the spec says is fixed.

A constant `value={null}` also never syncs while typing. On `main`, the DOM change handler covered all of these.

**Verified:** executed. Mapping to `null` and to `undefined` failed in `onSubmit`, `onBlur` and `onChange` modes, while mapping to `''` passed in all three. The async case showed "foob is taken" on an empty input.

**Suggested fix:** don't drop nullish transitions. When `serializedValue` is undefined, sync from the live DOM value (`validation.inputRef.current?.value ?? ''`), because React leaves the DOM text alone for nullish values. For a constant `null`, either treat nullish as uncontrolled in `onChange` or use the two-path design from finding 5.

### 5. `processedValueRef` and the two-path design don't exist

- **Category:** (c) implementation differs from the described design
- **Location:** `packages/react/src/field/control/FieldControl.tsx:142-146`
- **Spec:** "`Field.Control` needs one guard the others do not, because it has two paths: the DOM change event and the controlled prop. `processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice."

**What the code does:** there is no `processedValueRef` anywhere in the package source. The change handler exits for controlled inputs, and only the prop path updates field state.

**Why it matters:** the stated goal of validating once per keystroke is met, and an existing test confirms it. The behaviour still differs from the description: if the consumer rejects or normalizes an edit back to the same value, nothing is validated and no server error is cleared. This design is also the root cause of findings 4 and 7.

**Verified:** search for the identifier, code reading, and the existing test run.

**Suggested fix:** either update the spec to describe the prop-only design and its reject/rewrite semantics, or implement the described guard. The guard would also resolve the user-edit cases in finding 4.

### 6. `data-filled` sticks when a control remounts with an empty controlled value

- **Category:** (c) wrong implementation; regression from `main`
- **Location:** `packages/react/src/field/control/FieldControl.tsx:99-103`
- **Spec:** "Setting the value from code, such as a clear button or a form library reset, updated the input text but not filled, dirty, or validity"

**What the code does:** the mount effect now only ever calls `setFilled(true)`. `main` also called `setFilled(false)` when `value === ''`. `useValueChanged` doesn't fire on a new instance's first render, so nothing resets the state held in `Field.Root`.

**Why it matters:** `data-filled` stays on an empty field in two cases: a reset that also changes the control's `key`, and a value cleared while the control is conditionally hidden. Floating-label styles would be wrong.

**Verified:** executed for both cases.

**Suggested fix:** restore the false branch on mount, for example `setFilled(Boolean(validation.inputRef.current?.value))`. Check that this doesn't add a render or break fields whose filled state comes from elsewhere.

### 7. Controlled inputs no longer honour a prevented native event

- **Category:** (b) unrequested behaviour change
- **Location:** `packages/react/src/field/control/FieldControl.tsx:144-156`
- **Spec:** no line asks for this. The nearest is "Two smaller fixes ride along", which doesn't mention it.

**What the code does:** the `event.nativeEvent.defaultPrevented` check is now reached only for uncontrolled inputs. For controlled inputs, the prop echo clears errors and validates regardless. On `main` the check applied to both.

**Why it matters:** with a prevented `input` event and a consumer that still updates state, `validate` runs and the server error is cleared. The existing test "does not clear errors or validate when change is prevented" covers only the uncontrolled case. This is lower severity than the other Spec findings.

**Verified:** executed. The controlled version of that test gave one `validate` call and the server error was gone.

**Suggested fix:** carry the prevented state from the handler to the next prop echo, or document the change as intended.

### Spec claims that hold

- **Sibling controls:** all nine named controls use `useValueChanged` and call `clearErrors` (read only).
- **Dirty baseline:** the serialized value is registered, and dirty clears for numbers (existing test) and arrays (scratch test).
- **Programmatic string changes:** filled and dirty update. A resolved custom error clears in `onSubmit`, `onBlur` and `onChange` modes. A pending async validator for the old value is discarded (tested in `onChange` mode).
- **Single validation:** a controlled keystroke validates once.

---

**Summary:** Standards has 1 finding, the worst being the duplicated field-state sync sequence (S1, judgement call). Spec has 7 findings, the worst being controlled fields going stale when a cleared value maps to `null` or `undefined`, a regression from `main` (finding 4).
