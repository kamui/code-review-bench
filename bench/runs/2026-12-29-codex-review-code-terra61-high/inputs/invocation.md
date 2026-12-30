Read the frozen review-code skill at `{SKILL_PATH}` and apply it in one-shot mode. Review the local committed range `main...review-head` under `{CLONE_PATH}`. Use the frozen pull-request packet below as the supplied context. Execution is auto within the shared policy and target allowance. No publication or upstream lookup is authorized. Give each of the skill's two readers a fresh session with `fork_turns=none`, model `{MODEL}` and effort `{EFFORT}`, and wait for both. Use the skill's finalizer with `--export-dir {REPORT_ROOT}` to export the native five artifacts. Return the finalizer's status, paths and unresolved questions.

Pull-request packet:

{PACKET}
