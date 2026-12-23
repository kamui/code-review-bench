# Owner ruling: the published selection, second receipt

Saved human ruling of 2026-12-23 on which `/review-code` setups the published selections hold. The entry holds the question and the owner's answer, as the session that asked relayed them.

## Remove the older `/review-code` setups from both editions

The owner first raised the removal shortly before the question: "FYI I plan on removing the old review-code skill bench data too if i can. I have no benched the new review-code skill yet."

Question as shown, about 12:20 AM US Eastern on 2026-12-23: "When should the old `/review-code` setups come out? I recommend swapping them when your new results are ready, so the site always shows some `/review-code` results."

An earlier message in the same session had said what removal means: the setups leave the site, their claims and grades are pruned from the current records, the raw runs and evidence stay in the repository, and the last-push edition goes from 19 setups to 12.

Owner's answer: "asap, as the new results will take some time, b/c we will need to do a regrade round".

Decision: `bench/scoreboard.current.json` no longer selects its eight `review-code` configurations, and `bench/scoreboard.last-push.json` no longer selects its seven. The runs, attempts, reviews, assessments, audits and archives stay in the repository. The reason is that a new version of the skill replaces them, not any setup's score. The [removal record](../../../docs/research/remove-review-code-2026-12-23/README.md) lists every dropped id.
