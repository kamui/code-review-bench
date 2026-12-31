## Review: [field] Sync controlled value changes with field state

### Context

PR #5460 synchronizes field state with controlled values. **Request changes** because the new path can lose the dirty baseline, clear the wrong server error, and leave validation stale.

The reviewed head already calls `clearErrors(name)` on prop changes, consistent with Switch and the forms handbook. It uses the accepted prop as the sole source for controlled changes. This correctly handles rejected and rewritten text without the `processedValueRef` described in the PR.

### Correctness

#### Regressions

**Respect prevention on controlled edits** — `packages/react/src/field/control/FieldControl.tsx:105–114`

With `onValueChange={setValue}`, a prevented native input still reaches the callback. The controlled branch returns before the event guard, then the prop update clears the server error and calls `validate` once. On `main`, `defaultPrevented` suppressed both. Calling `details.cancel()` while echoing the value also bypasses the new guard. Carry suppression through the matching controlled update only. Extend the prevented-input test to check that the error survives and a later independent update still validates.

**Preserve the baseline on first enable** — `packages/react/src/field/control/FieldControl.tsx:110–114`

Start disabled with `value=""`, then enable with `value="A"` and `validationMode="onChange"`. Registration queues the first baseline, but synchronous validation writes back the previous `initialValue` of `null`. After `A → B → A`, `data-dirty` stays set. On `main`, registration retained `A`. Make the first registered baseline available before comparing dirty state and preserve it when publishing validity. Test this enable-and-populate sequence.

**Invalidate pending validation after cancellation** — `packages/react/src/field/control/FieldControl.tsx:153–156`

In an uncontrolled field, start async validation for `old`, then cancel the edit to `new`. The DOM retains `new`, but skipping `validation.change` also skips invalidation. Resolving the first promise displayed the error for `old`. On `main`, the next change advanced the validation ID. If the DOM value changed, cancel pending debounce work and invalidate the previous request without validating the canceled edit. Cover this with a deferred promise.

**Keep native checkbox changes observable** — `packages/react/src/field/control/FieldControl.tsx:144–146`

After submitting an unchecked `<Field.Control type="checkbox" value="yes" required />`, checking it makes native validity pass but leaves `aria-invalid` set. The constant submission value triggers the early return and never changes, so the new effect never revalidates. The previous handler ran on each toggle. Keep the event path for native checkbox and radio inputs whose state changes through `checked`. Test checking the required box after submit.

**Clear filled state on an empty remount** — `packages/react/src/field/control/FieldControl.tsx:99–103`

Replacing a prefilled control with a keyed `value=""` control under the same `Field.Root` leaves `data-filled` on the empty field. The mount effect only sets `true`, and `useValueChanged` skips the initial value. The previous effect explicitly cleared this state. Set filled from the mounted input’s value in both directions and cover a keyed replacement under a persistent root.

**Clear the error for the current name** — `packages/react/src/field/control/FieldControl.tsx:110`

With an unnamed root, changing the control’s `name` from `first` to `second` and its value together deleted the error for `first` and kept the error for `second`. The context still contains the previous registered name when the new effect runs. On `main`, a prop update left the previous name’s error intact. Resolve the explicit root name or current control name from the updated registration before clearing errors. Test with a stable error map containing both names.

**Skip validation for an excluded control** — `packages/react/src/field/control/FieldControl.tsx:105–114`

Changing the value of a disabled `Field.Control` inside an enabled `Field.Root` with `validationMode="onChange"` called the custom validator and displayed its error. The `!disabled` registration guard does not protect this new effect. Validation falls back to the input ref. Keep filled state synchronized, invalidate obsolete work, and skip starting validation while disabled. Cover the control-level `disabled` prop.

**Use the value the input actually holds** — `packages/react/src/field/control/FieldControl.tsx:112–114`

Setting a controlled email input to three spaces produced an empty DOM value, yet `validate` received three spaces alongside `formValues.email === ""`. The filled-state mismatch existed on `main`. Passing conflicting values to the validator on prop changes is new. Read the committed input value for change validation and filled state, and use the same normalization for dirty comparisons and baseline capture.

#### Pre-existing issues the PR claims to fix

**Honor cancellation before changing field flags** — `packages/react/src/field/control/FieldControl.tsx:149–153`

An uncontrolled edit canceled with `details.cancel()` still sets `data-dirty` and `data-filled`. `setDirty(true)` also records that the field has been edited for required validation. The new test checks only the validator call count. Check cancellation before updating either flag and assert both remain unchanged in the cancellation test.

**Clear focus when the control disappears or becomes disabled** — `packages/react/src/field/control/FieldControl.tsx:119–123`

The moved effect still handles only autofocus. When a focused control unmounts or becomes disabled without a blur, the surviving root retains `data-focused`. Both cases reproduced in jsdom. Clear focus on disable and unmount when this control owns it. Test both transitions while keeping `Field.Root` mounted.

### Readability and simplicity

The comment at the controlled early return explains why rewritten values wait for the prop update. The two files remain small, and I found no orphaned code.

### Architecture

Reusing `useValueChanged` follows sibling controls. The registration helper also supplies values to public APIs.

**FYI — Registration changes public value types** — `packages/react/src/field/control/FieldControl.tsx:90–97`

The serialized value also feeds `Field.Validity.initialValue` and submit or imperative validation. With `value={5}`, submit validation now receives `"5"` where `main` passed `5`. This can affect validators that compare strictly against numbers.

### Security

The diff introduces no dependencies, new trust boundaries, or unsafe rendering paths. I found no security issue.

### Performance

**Consider: Scope the render-count guarantee** — `packages/react/src/field/control/FieldControl.test.tsx:47–80`

The new test uses the default validation mode. With `validationMode="onChange"`, the same two steady-state edits caused four renders. Validation now publishes validity in a layout effect after the parent’s value update. Name the mode in the test and measure `onChange` separately so the cost of immediate validation is explicit.

### Verification

- Verified a clean `review-head` at `14d39e5d1ad6b7aca2fb067415dba09c6bea219b` before testing and after review. The merge-base is `30b8ea2004fa999bed151204208676c6c0a9d261`. `git diff --check main...review-head` passed.
- The FieldControl, FieldRoot, Input, and Form jsdom suites had **165 passes and 4 skips**. Of 19 private scratch cases, 13 reproduced the issues above and 6 passed. Passing cases covered array equality, rewritten and rejected edits, required clearing, stale async results, server-error clearing, and numeric submit serialization.
- The packet contains no head build or manual test results. I ran no build or browser checks. I skipped condition inversion because the checkout was read-only and the execution policy permitted scratch tests without authorizing a modified disposable copy.

### Verdict

**Request changes** — Resolve the required correctness issues and add regression coverage before merging.
