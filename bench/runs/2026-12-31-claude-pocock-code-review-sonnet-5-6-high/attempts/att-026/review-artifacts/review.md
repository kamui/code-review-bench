Review of `main...review-head` (commit `14d39e5d1`). The spec is the pull-request body. Standards sources were `CONTRIBUTING.md`, `test/README.md` and the PR template; `AGENTS.md` and `CLAUDE.md` were not used. Spec runtime results come from the Spec reviewer's jsdom runs; nothing was checked in a real browser.

## Standards

No hard violations of a documented standard. There are two minor judgement calls.

#### S1. Possible Duplicated Code: field-state sync written twice

- **File:** `packages/react/src/field/control/FieldControl.tsx`, lines 110–114 (controlled path) and 149–155 (uncontrolled path)
- **Type / severity:** judgement call, low
- **Code:**
  ```ts
  // useValueChanged
  clearErrors(name);
  setDirty(serializedValue !== (validityData.initialValue ?? ''));
  setFilled(serializedValue !== '');
  validation.change(serializedValue);

  // onChange
  setDirty(inputValue !== (validityData.initialValue ?? ''));
  setFilled(inputValue !== '');
  ...
  clearErrors(name);
  validation.change(inputValue);
  ```
- **Why it matters:** this diff splits one sync rule into two paths. A later change to how dirty or filled is derived, or to the "update dirty before validating" ordering, has to be made in both, or controlled and uncontrolled inputs will drift apart. The ordering comment sits only on the `onChange` copy.
- **Suggested fix:** extract two local helpers, one for dirty and filled (`syncDirtyFilled(next: string)`) and one for `clearErrors` plus `validation.change`. The uncontrolled path can keep its `defaultPrevented` / `isCanceled` gate between them. Sibling components (`SwitchRoot`, `CheckboxRoot`) also write inline sync blocks, so keeping it as is would be defensible.

#### S2. Possible Duplicated Code: render-counting control in two tests

- **File:** `packages/react/src/field/control/FieldControl.test.tsx`, lines 26–29 and 58–61
- **Type / severity:** judgement call, nit
- **Code:**
  ```tsx
  render={(props) => {
    renderCountRef.current += 1;
    return <input {...props} />;
  }}
  ```
- **Why it matters:** both tests depend on the same way of counting renders, so a change to it has to be made twice.
- **Suggested fix:** a small `renderCounted(renderCountRef)` helper in the test file. Leaving it inline is also reasonable for two uses.

## Spec

There are six findings. The existing `FieldControl.test.tsx` passes (26 passed, 1 skipped), but it covers none of the failures below. Line numbers are from head.

### (a) Missing or partial

#### P1. The `data-focused` fix is not in the diff (high)

> "A control that unmounts or becomes disabled while focused no longer latches `data-focused`, since no blur fires in that path."

- **Location:** `packages/react/src/field/control/FieldControl.tsx`, lines 118–122 and 158–167. The only `setFocused` calls are still autoFocus, `onFocus` and `onBlur`, with no cleanup on unmount or disable.
- **Failure:** focus the control, then unmount it while `Field.Root` stays mounted: the root keeps `data-focused`. Focus it, then set `disabled`: `data-focused` also stays. In jsdom the disabled input remains `activeElement`, so no blur fires.
- **Status:** confirmed by running, and unchanged from `main`. The PR claims a fix that doesn't exist.
- **Why it matters:** focus styling stays on, and a reviewer or changelog reader would believe this is fixed.
- **Suggested fix:** add a layout effect that calls `setFocused(false)` when a focused control becomes disabled, plus a cleanup that does the same on unmount. Add tests for both.

#### P2. `details.cancel()` still lets dirty and filled update (medium)

> "`details.cancel()` in `onValueChange` now stops the internal handling. It was ignored."

- **Location:** `packages/react/src/field/control/FieldControl.tsx`, lines 148–155. `setDirty` and `setFilled` run before the `isCanceled` check, which only guards `clearErrors` and validation.
- **Failure:** use an uncontrolled control with `onValueChange={(v, d) => d.cancel()}` and type `a`. The root gets `data-dirty` and `data-filled`.
- **Status:** confirmed by running. Dirty and filled behave as on `main`; only the validation and error part is fixed.
- **Why it matters:** the field state still reacts to a change the consumer canceled.
- **Suggested fix:** return right after `onValueChange` if `details.isCanceled`, and assert dirty and filled in the cancel test.

### (b) Not asked for

#### P3. Programmatic changes now call `clearErrors(name)`, which the spec says they don't (high)

> "The sibling controls also call `clearErrors(name)` when their value changes. This PR does not, so a programmatic change clears a server error on a Switch but not on an Input."

- **Location:** `packages/react/src/field/control/FieldControl.tsx`, line 110.
- **Failure:** render `<Form errors={stableErrors}>` with a controlled `Field.Control`, then clear the value from a button. The server error disappears. On `main` it stays.
- **Status:** confirmed by running, and introduced by this diff. With an inline `errors={{…}}` object the error comes back on rerender, because `Form` resets its errors, which can hide the change in quick testing.
- **Why it matters:** the code settles the spec's "Open question" while the description says it is still open. A maintainer would be deciding something the code has already decided.
- **Suggested fix:** either remove line 110, or keep it (it matches the sibling controls), rewrite that section of the PR body and add a test.

#### P4. Submit-time `validate` now receives a string (low)

> "The control now registers the serialized value, so the baseline and the comparison agree."

- **Location:** `packages/react/src/field/control/FieldControl.tsx`, lines 86–97.
- **Failure:** with `value={5}`, `actionsRef.current.validate()` calls `validate("5")`; on `main` it was `validate(5)`. By reading the code, submit uses the same path, and array values arrive comma-joined.
- **Status:** confirmed by running for `validate()`; introduced by this diff.
- **Why it matters:** this follows from the requested change and now matches what on-change validation receives. However, a validator using `typeof value === 'number'` would break.
- **Suggested fix:** mention it in the PR body or changelog.

### (c) Implemented, but wrong

#### P5. Controlled mode skips the change handler entirely, with no `processedValueRef` guard (medium)

> "`Field.Control` needs one guard the others do not, because it has two paths: the DOM change event and the controlled prop. `processedValueRef` records the value the change handler just handled, so the prop echo does not validate the same keystroke twice."

- **Location:** `packages/react/src/field/control/FieldControl.tsx`, lines 142–146. There is no `processedValueRef` in the code. Instead, `onChange` returns early whenever `value !== undefined`, and everything depends on the prop changing.
- **Failure:** a single keystroke does validate only once, but these cases regress from `main`:

  | Case | `main` | head |
  |---|---|---|
  | `type="checkbox" value="yes"` with `validationMode="onChange"`, then click | validates once, `data-valid` | `validate` never called, no `data-valid` |
  | `value={null}` with no handler, then type `a` (React warns; not allowed by the TS type) | validates, dirty and filled | no validation, dirty or filled |
  | Controlled input whose native `input` event was `preventDefault()`ed | no validation, server error kept | validates and clears the error |

- **Status:** all three confirmed by running, and introduced by this diff.
- **Why it matters:** a static `value` on a checkbox or radio is standard HTML, and its prop never changes when the box is toggled. The `preventDefault` guard (the React #9023 workaround) now applies only to uncontrolled inputs.
- **Suggested fix:** either implement the described design (handle the keystroke in `onChange`, record it in `processedValueRef`, skip the matching echo), or limit the early return to text-like inputs with a non-null value. The first option needs care so that values the consumer rejects or rewrites still don't reach field state.

#### P6. A remounted empty control stays `data-filled` (medium)

> "Setting the value from code, such as a clear button or a form library reset, updated the input text but not filled, dirty, or validity"

- **Location:** `packages/react/src/field/control/FieldControl.tsx`, lines 99–103. The new mount effect only ever calls `setFilled(true)`; the old effect also set `false` for `value=""`. `useValueChanged` doesn't run on mount.
- **Failure:** render `<Field.Control key={1} value="abc">`, then rerender with `key={2} value=""`, as a keyed reset would. The root keeps `data-filled` while the input is empty. On `main` it is cleared.
- **Status:** confirmed by running, and introduced by this diff.
- **Why it matters:** the field reports itself as filled when it is empty.
- **Suggested fix:** set filled both ways on mount, for example `setFilled(Boolean(validation.inputRef.current?.value))`, taking care with multiple controls or other effects that set it.

**Summary:** Standards: 2 findings, both judgement calls; the worst is the duplicated field-state sync (S1, low). Spec: 6 findings; two are rated high and neither is ranked above the other: the claimed `data-focused` fix is absent (P1), and the code calls `clearErrors` although the description says it does not (P3).
