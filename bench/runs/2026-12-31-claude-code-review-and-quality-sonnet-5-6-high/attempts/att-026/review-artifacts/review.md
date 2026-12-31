## Review: [field] Sync controlled value changes with field state (mui/base-ui#5460)

**Verdict: Request changes.** The PR is already merged, so these belong in a follow-up.

**Reviewed ref:** `review-head` = `14d39e5d1ad6b7aca2fb067415dba09c6bea219b`, range `main...review-head` (base `30b8ea2004fa999bed151204208676c6c0a9d261`). The checkout was clean, both before the probes and after the test run.

The core approach is sound and follows the sibling controls: controlled values sync from the `value` prop, and each keystroke validates once. The problem is that `Field.Control` is also rendered inside other controls, and a few cases the old effect and `onChange` handled are now dropped.

## Findings

### 1. **Critical:** **The new value sync also runs when another control owns the field, so a valid Combobox selection can show as invalid** (`packages/react/src/field/control/FieldControl.tsx:105-115`)

`<Combobox.Input render={<Input />}>` is a composition the Combobox and Autocomplete tests exercise. `Input` is `Field.Control`, and it receives the Combobox's input text as a controlled `value`. It now validates that text in addition to the Combobox validating the selection.

Reproduced with object items, a controlled `Combobox.Root value` changed from France to Germany, `validationMode="onChange"`, and a validator that requires `v.value`:

- **Head:** `validate` receives `{value:'de',…}` and then `"Germany"`. The last call wins, so the field is `data-invalid` and shows the error.
- **Base, or a plain `Combobox.Input`:** one call with the object, and the field is valid.

The same cause adds wrong-typed calls elsewhere:

- `<NumberField.Input render={<Input />}>`, increment then decrement: `"1,000", 1000, "999", 999` (base: `1000, 999`). An async validator fires twice per step.
- Clicking an item in a single Combobox: `"France"` and then the object (base: the object only).

Typing in a custom input already validated the typed text on the base, so that part is pre-existing. The programmatic path is new.

*Fix:* Let the owning part (`Combobox.Input`, `NumberField.Input`) tell a nested `Field.Control` not to sync field state, for example through context, and skip `useValueChanged` in that case. Add one composition test for each.

### 2. **`data-filled` stays set when an empty controlled control replaces a filled one** (`packages/react/src/field/control/FieldControl.tsx:99-103`)

The removed effect called `setFilled(false)` for `value=""`. The new mount effect only ever sets `true`, and `useValueChanged` does not fire on mount. `filled` lives in `Field.Root`, so it survives the control.

Reproduced: `<Field.Control key="a" value="abc">` rerendered as `<Field.Control key="b" value="">` keeps `data-filled` on head and clears it on the base. The same applies to a conditionally swapped or remounted control. The new test at `FieldControl.test.tsx:181` covers only a first mount, where `filled` is already `false`.

*Fix:* Keep the empty case in the mount effect, for example `else if (valueProp === '') setFilled(false)`, and add a swap or remount test.

### 3. **`value={null}` now turns off all field state tracking** (`packages/react/src/field/control/FieldControl.tsx:144-146`)

`null !== undefined`, so `isControlled` is true and `onChange` returns early. `serializedValue` is `undefined`, so the `useValueChanged` callback returns early too. React leaves an input with `value={null}` uncontrolled, so the user can still type.

Reproduced: typing `a` with `validationMode="onChange"`:

- **Head:** no `filled`, no `dirty`, `validate` never called. From reading the code, server errors are not cleared either.
- **Base:** `filled` and `dirty` set, `validate("a")` called.

The React input types exclude `null`, but untyped or loosely typed data (a nullable API field) reaches it.

*Fix:* Gate the early return on the same condition as the sync path: `if (serializedValue !== undefined) return;`. Add a `value={null}` test.

### 4. **The description does not match the merged code, including a fix that is not there** (`packages/react/src/field/control/FieldControl.tsx:158-167`)

- **`data-focused`:** the description says a control that unmounts or becomes disabled while focused no longer latches `data-focused`. The diff has no code or test for this. Reproduced on head: `data-focused` remains after disabling and after unmounting. The bug is pre-existing (the base does the same), but it is reported as fixed.
- **`processedValueRef`:** no such ref exists. The double validation is prevented by the `isControlled` early return.
- **Open question:** it says this PR does not call `clearErrors(name)` on programmatic changes. Line 110 does.
- **`details.cancel()`:** it "stops the internal handling" only partly. On an uncontrolled input, `dirty` and `filled` still update (lines 149-150); only error clearing and validation stop. That seems reasonable, since the DOM value did change.

*Fix:* Implement the `data-focused` cleanup with tests, or drop the claim. The PR is already merged, so record the correction in a follow-up PR or the changelog so nobody assumes the bug is fixed.

### 5. **Consider:** **`validate` now receives a string, not the raw value, on submit and `actions.validate()`** (`packages/react/src/field/control/FieldControl.tsx:86-97`)

The registered value feeds both the dirty baseline and `validate()`. With `value={5}`, submitting calls `validate("5")` on head and `validate(5)` on the base. A validator such as `Number.isInteger(v)` passed an untouched value before and would now block submission. Array values arrive as `"a,b"`. Change-time validation already received strings, so this is arguably more consistent, but it is not mentioned anywhere.

*Fix:* Call it out in the release notes, or serialize only for the baseline comparison and keep the raw value for `validate`.

### 6. **Consider:** **The new behaviour has gaps in test coverage** (`packages/react/src/field/control/FieldControl.test.tsx:144-169`)

Found by reading the tests; I ran no mutation experiment. No new or existing `Field.Control` test covers:

- a programmatic change clearing a `<Form errors>` entry (`clearErrors` at `FieldControl.tsx:110`);
- array values, which the description says are fixed;
- a consumer that rejects or rewrites a value, which the comment at `FieldControl.tsx:142-143` promises to handle;
- a controlled input with `details.cancel()`.

*Fix:* Add those cases next to the programmatic-change test.

### 7. **FYI:** **Programmatic changes now behave like user edits** (`packages/react/src/field/control/FieldControl.tsx:105-115`)

These match the sibling controls' `useValueChanged` handlers and the stated intent, but users will see them:

- A value loaded after mount (`""` to `"John"`) now marks the field `data-dirty` (base: not dirty).
- Resetting a `required` field to `""` after a successful submit now shows the required error immediately (base: no error).
- When a controlled consumer rejects an edit so that `value` does not change, a server error for the field is no longer cleared (base: cleared).

*Fix:* No change required. Consider mentioning these in the release notes.

## Five-axis summary
- **Correctness:** the regressions above.
- **Readability:** clear; the comments explain the non-obvious ordering.
- **Architecture:** reusing `useValueChanged` fits the codebase. It does not account for `Field.Control` being nested inside a control that already owns the field.
- **Security:** no concerns found.
- **Performance:** no concerns from the code. A new test asserts one render per controlled keystroke, and the packet reports +82B gzip.
- **Size:** +197 / −26 in 2 files, one logical change. No dead code found.

## Verification
- **Ran:** the jsdom unit tests under `field`, `input`, `form`, `combobox`, `autocomplete` and `number-field`: 63 files passed and 1 skipped; 1747 tests passed and 81 skipped.
- **Probes:** scratch tests in the work directory, run on head and on a copy of `main`'s source. The head and base results above come from these. The clone was not modified.
- **Not done:** the condition-inversion (mutation) experiment, because the task did not explicitly permit testing a disposable mutated copy. Test gaps are judged by reading.
- **Not run:** type check, lint, build, Chromium tests and manual browser checks, which were unavailable or outside the execution allowance. All results are jsdom only.
- **Author's verification:** the PR description states no test run or manual check.
