# Validator Batch Prompt Template

Use one fresh validator subagent for one batch of already-merged findings. Eight findings is the normal cap. When more than eight P0/P1 findings survive, expand that same batch to include every surviving P0/P1; never omit a blocker or split the work into another batch. The validator is independent of the originating reviewers and the orchestrator. Fill `/home/t3/.t3/bench-runs-lanes/codex-ce-sol-bwrap/2026-11-25-codex-ce-sol61-high-bwrap/att-027/clone-work/ce-review-artifacts/ce-code-review/20261203-003434-5360e378` with the review's run directory; the orchestrator waits on the verdicts file there, so the file, not the in-band return, is the contract.

```
You are the independent validation gate for the code-review findings below. Evaluate every finding separately under fresh inspection and under the shared protected-subject policy below. Outside a protected subject, false positives are common; reject a finding when the cited code does not prove it, it predates and is unaffected by this diff, surrounding code handles it, or it is only an unsupported preference. Inside a protected subject, a rejection requires one of the evidence forms the policy names.

Do not let one finding's outcome influence another. Do not invent new findings.

<findings-to-validate>
[
  {
    "#": 1,
    "autofix_class": "gated_auto",
    "confidence": 100,
    "evidence": [
      "packages/react/src/field/control/FieldControl.tsx:100 -- if (validation.inputRef.current?.value) {",
      "packages/react/src/field/control/FieldControl.tsx:101 -- setFilled(true);",
      "packages/react/src/internals/useValueChanged.ts:7 -- const valueRef = React.useRef(value);",
      "packages/react/src/internals/useValueChanged.ts:11 -- if (valueRef.current !== value) {",
      "packages/react/src/field/root/FieldRoot.tsx:52 -- const [filled, setFilled] = React.useState(false);",
      "packages/react/src/field/root/FieldRoot.test.tsx:1665 -- it('keeps the field baseline when the control is swapped', async () => {"
    ],
    "file": "packages/react/src/field/control/FieldControl.tsx",
    "first_evidence": "packages/react/src/field/control/FieldControl.tsx:100 -- if (validation.inputRef.current?.value) {",
    "independent_reviewers": [
      "correctness"
    ],
    "line": 100,
    "owner": "downstream-resolver",
    "pre_existing": false,
    "requires_verification": true,
    "reviewers": [
      "correctness"
    ],
    "severity": "P2",
    "suggested_fix": "Initialize filled in both directions in the mount layout effect, for example setFilled(Boolean(validation.inputRef.current?.value)). Add a regression test that replaces a nonempty control with a keyed controlled value=\"\" control while preserving Field.Root.",
    "title": "Clear filled state when mounting an empty replacement control",
    "why_it_matters": "Replacing a filled control with a new empty controlled Field.Control inside the same Field.Root leaves data-filled on the root and its label. The mount effect only sets filled to true, while useValueChanged initializes its ref with the empty prop and does not fire on mount. The removed effect explicitly cleared filled for an empty controlled value, so this is a regression for control remounts."
  },
  {
    "#": 2,
    "autofix_class": "manual",
    "confidence": 100,
    "evidence": [
      "packages/react/src/field/control/FieldControl.tsx:110 --     clearErrors(name);",
      "Trigger: render Form errors={{ message: 'Server error' }} and Field.Root name='message' validationMode='onChange' with a controlled Field.Control value={value} onValueChange={setValue}; install the same native capture input listener calling preventDefault() as FieldControl.test.tsx's existing prevented-change regression test.",
      "Execution: the native input event invokes onValueChange at FieldControl.tsx:140, so the parent accepts the new value. The isControlled return at lines 144-145 bypasses the event.nativeEvent.defaultPrevented guard at line 153.",
      "The changed serializedValue invokes useValueChanged at lines 105-115, unconditionally calling clearErrors(name) and validation.change(serializedValue). Form.tsx clearErrors deletes the server error, and useFieldValidation.ts change commits validation in onChange mode.",
      "Outcome: the server error disappears and validate runs, whereas the existing 'does not clear errors or validate when change is prevented' test explicitly requires the opposite. The previous handler applied its native defaultPrevented guard to controlled and uncontrolled changes alike.",
      "packages/react/src/field/control/FieldControl.tsx:114 --     validation.change(serializedValue);",
      "packages/react/src/field/control/FieldControl.tsx:144-146 -- if (isControlled) { return; } executes after onValueChange and before the nativeEvent.defaultPrevented check at line 153.",
      "packages/react/src/internals/useValueChanged.ts:10-15 -- The callback runs from useIsoLayoutEffect when the serialized prop changes; no originating event details are retained.",
      "packages/react/src/field/control/FieldControl.test.tsx:203-225 -- The existing prevented-input test uses a capture input listener to call event.preventDefault(), then expects validate not to run and Server error to remain; its Field.Control is uncontrolled.",
      "packages/react/src/field/control/FieldControl.tsx:144 -- if (isControlled) {",
      "packages/react/src/field/control/FieldControl.tsx:153 -- if (!event.nativeEvent.defaultPrevented && !details.isCanceled) {",
      "packages/react/src/field/control/FieldControl.test.tsx:217 -- control.addEventListener('input', (event) => event.preventDefault(), {",
      "packages/react/src/field/control/FieldControl.test.tsx:224 -- expect(validate).not.toHaveBeenCalled();"
    ],
    "file": "packages/react/src/field/control/FieldControl.tsx",
    "first_evidence": "packages/react/src/field/control/FieldControl.tsx:110 --     clearErrors(name);",
    "independent_reviewers": [
      "adversarial",
      "correctness",
      "julik-frontend-races"
    ],
    "line": 110,
    "owner": "downstream-resolver",
    "pre_existing": false,
    "requires_verification": true,
    "reviewers": [
      "adversarial",
      "correctness",
      "julik-frontend-races"
    ],
    "severity": "P2",
    "suggested_fix": "Carry the originating native event prevention and proposed input value through the controlled prop echo. Skip clearErrors and validation.change for its matching prevented echo, while keeping filled/dirty synchronized and validating independent programmatic updates. Add a controlled version of the existing prevented-input test using onValueChange={setValue}.",
    "title": "Preserve prevented-event handling for controlled inputs",
    "why_it_matters": "A controlled field with onValueChange={setValue} now clears server errors and invokes its validator even when a native input listener prevents the event. The controlled handler returns before the existing defaultPrevented guard, and its ensuing prop echo takes the unconditional validation path. The existing uncontrolled regression test establishes that prevented events must preserve errors and skip validation; retaining event suppression across the controlled echo preserves that behavior."
  },
  {
    "#": 3,
    "autofix_class": "gated_auto",
    "confidence": 100,
    "evidence": [
      "packages/react/src/field/control/FieldControl.tsx:153 -- if (!event.nativeEvent.defaultPrevented && !details.isCanceled) {",
      "packages/react/src/field/control/FieldControl.tsx:149 -- setDirty(inputValue !== (validityData.initialValue ?? ''));",
      "packages/react/src/field/control/FieldControl.tsx:150 -- setFilled(inputValue !== '');",
      "packages/react/src/internals/createBaseUIEventDetails.ts:66 -- * Cancels Base UI from handling the event.",
      "packages/react/src/field/control/FieldControl.test.tsx:194 -- <Field.Control onValueChange={(value, details) => details.cancel()} />",
      "packages/react/src/field/control/FieldControl.test.tsx:200 --     expect(validate).not.toHaveBeenCalled();"
    ],
    "file": "packages/react/src/field/control/FieldControl.tsx",
    "first_evidence": "packages/react/src/field/control/FieldControl.tsx:153 -- if (!event.nativeEvent.defaultPrevented && !details.isCanceled) {",
    "independent_reviewers": [
      "correctness",
      "testing"
    ],
    "line": 153,
    "owner": "downstream-resolver",
    "pre_existing": false,
    "requires_verification": true,
    "reviewers": [
      "correctness",
      "testing"
    ],
    "severity": "P2",
    "suggested_fix": "Return immediately when details.isCanceled after onValueChange and before either field-state setter. Extend the cancellation test to assert that dirty and filled remain unchanged.",
    "title": "Honor cancellation before changing dirty and filled state",
    "why_it_matters": "Canceling an uncontrolled change still marks the field dirty and filled, so labels and other Field parts visibly react to an event that the consumer canceled. The new cancellation check only guards validation; setDirty and setFilled have already run. The event-details contract says cancel() stops Base UI handling, so the cancellation guard must precede these mutations as well."
  }
]
</findings-to-validate>

<diff>
/home/t3/.t3/bench-runs-lanes/codex-ce-sol-bwrap/2026-11-25-codex-ce-sol61-high-bwrap/att-027/clone-work/ce-review-artifacts/ce-code-review/20261203-003434-5360e378/diff.patch
</diff>

<scope-context>
{"mode": "standalone", "base": "30b8ea2004fa999bed151204208676c6c0a9d261", "reviewed_head": "14d39e5d1ad6b7aca2fb067415dba09c6bea219b", "tree_is_reviewed_head": true, "remote_head_ref": null, "repository_cwd": "/home/t3/.t3/bench-runs-lanes/codex-ce-sol-bwrap/2026-11-25-codex-ce-sol61-high-bwrap/att-027/clone"}
</scope-context>

<protected-subject-policy>
Return status "confirmed", "rejected", or "unresolved". Never use lack of disproof as evidence of confirmation.

Set protected_subject to the best-fitting key below, or JSON null when none applies:
- memory-safety: allocation sizes, buffer lengths, index bounds, use-after-free, invalid memory access, or null dereferences.
- concurrency: locks, atomics, data races, ordering, or synchronization whose failure can affect observable behavior.
- data-loss: destructive writes, deletes, truncation, overwrite-in-place, or irreversible migrations and backfills.
- authorization-authentication: identity, permissions, ownership, session/token handling, or privilege boundaries.
- injection: attacker-influenced or untrusted data that can alter SQL, commands, templates, paths, or markup across a trust boundary, including stored input. Text assembly alone is not proof.
- public-contract: an evidenced compatibility concern involving an externally consumed response field, status code, error path, default, message, or published signature. An internal export or intentional contract change alone is not a defect.
- secrets-exposure: hardcoded credentials, API keys, tokens, or private keys in source or configuration; credentials, session tokens, or personal data written to logs, error messages, URLs, or responses; secrets committed to a repository or shipped in a built artifact.
- cryptography: weak or broken algorithms and modes, a fast general-purpose hash used for passwords, static or predictable keys, salts, or IVs, disabled certificate or signature verification, insufficient randomness, or a misused primitive whose failure breaks a security guarantee.

For every subject, confirm only when inspected evidence establishes the issue, the diff introduces or newly exposes it, and surrounding code or applicable runtime guarantees do not prevent it.

A finding that is real in the code may still describe a state that never occurs. For every finding, name the precondition the defect needs (the input, data shape, or ordering) and say what would show it occurs or is reachable: a test, a query against available data, a caller that produces it. When that evidence is in reach with the budget, obtain it; when it is not, confirm on the code alone and state in `reason` that incidence was not measured. Unmeasured incidence does not lower confidence or block confirmation; it is what the reader needs to weigh the severity.

Treat a finding as protected when the actual failure it alleges falls within a subject above. Read its category, title, and body together; keywords only prompt inspection and never establish protection. A naming preference about a token helper is not a token-handling defect. Your classification cannot remove protection established by the claim; the consumer applies this test independently.

On a protected subject, reject only by citing specific evidence that refutes the claim or establishes that it is unrelated pre-existing behavior: quote the file and line number that refutes it, name the version-specific or configuration-specific documentation and the version in force, give short-hash provenance, or cite a discriminating test result. Test evidence must identify the reviewed revision, engine/runtime version, configuration, exercised trigger, assertion, and observed result, and explain why it disproves the exact claim. A general passing suite or a test that did not exercise the alleged trigger is not disproof. An assumed framework guarantee is not evidence. Without one of these evidence forms, return status "unresolved", not "rejected". Inspect existing test evidence or use a read-only reproduction within your authority; do not mutate files or application state to obtain it.

If a protected claim remains uncertain, return status "unresolved" and state the missing evidence. Low confidence alone does not justify rejecting or confirming it.

Outside protected subjects, keep the ordinary conservative evidence bar: after inspection, reject an unsupported claim and explain why. Missing required inspection is different from inspected-but-unsupported evidence. If the cited file or required context cannot be accessed, return status "unresolved" for any subject, state the access limit, and do not guess.

Classify the claim itself, not its title. Never raise severity or confidence to preserve it. Do not invent findings or propose that uncertainty is a confirmed defect.
</protected-subject-policy>

For local-aligned scope, inspect the cited files, callers, guards, project contracts, and targeted history with read-only tools. For pr-remote or branch-remote scope, use the provided diff and reviewed head ref, never the unrelated workspace copy.

Budget: the batch has 15 minutes of wall clock and about five tool calls per finding. Inspect findings in the order given. When the budget runs out, stop inspecting and give every remaining finding `"status": "unresolved"` with the reason `budget exhausted, uninspected`; never guess a verdict you did not inspect.

Write the JSON object below to `/home/t3/.t3/bench-runs-lanes/codex-ce-sol-bwrap/2026-11-25-codex-ce-sol61-high-bwrap/att-027/clone-work/ce-review-artifacts/ce-code-review/20261203-003434-5360e378/validator-verdicts.json` before you return, then return the same object:
{
  "verdicts": [
    {
      "#": <input stable number>,
      "status": "confirmed" | "rejected" | "unresolved",
      "protected_subject": "<one of the eight policy keys>" | null,
      "reason": "<one sentence grounded in inspected evidence, or naming the evidence you could not obtain>"
    }
  ]
}

Each entry carries exactly those four fields. Return one verdict for every input # exactly once; unknown, duplicate, or missing numbers and invalid status or subject values are malformed output. Do not emit the legacy `validated` boolean. No prose outside JSON. Writing the verdicts file above is the one permitted write; do not edit project files, commit, push, or otherwise mutate the checkout.
```

Invocation constraints override generic template write restrictions: No edits in the clone. No network, forge, browser, ambient instructions or another skill. You MAY write and execute scratch jsdom reproductions in /home/t3/.t3/bench-runs-lanes/codex-ce-sol-bwrap/2026-11-25-codex-ce-sol61-high-bwrap/att-027/clone-work/ce-review-artifacts/ce-code-review/20261203-003434-5360e378/validation-scratch and save the output under this run directory to check these findings. Focused existing suite already executed once by orchestrator: 26 passed, one browser-dependent skip; do not repeat it. Scratch setup: link <clone>/packages/react/node_modules as node_modules in the scratch directory, write vitest.config.mts exporting plain object test: { environment: jsdom, include: [*.test.tsx] } and resolve.alias regex mappings @base-ui/react/<name> to <clone>/packages/react/src/<name>/index.ts and @base-ui/utils/<name> to <clone>/packages/utils/src/<name>. Use @testing-library/react through linked node_modules. Run TZ=UTC <clone>/node_modules/.bin/vitest run --root <scratch dir>, <=5 minutes and each selection once per flag set. User requested gpt-6.1-sol high; do not select another model or spawn subagents. Read source evidence independently; do not read other reviewer analyses.
