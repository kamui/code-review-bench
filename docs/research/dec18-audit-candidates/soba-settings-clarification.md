# Follow-up on Soba organisation selection and retention

On December 18, 2026, the owner confirmed the [separate-problems ruling](soba-settings.md) after discussing three heuristics.

## Owner’s questions

> Causal identity: Do both findings originate from the same specific implementation mistake?
>
> Invariant identity: Do both findings identify a violation of the same correctness requirement?
>
> Independent fixability: Can one finding be correctly resolved without resolving the other?

## Application to this case

- **Causal identity — no.** The organisation list and retention count each have their own plain environment variable read in different functions.
- **Invariant identity — yes.** Both settings should take effect the same way whether supplied by file or directly.
- **Independent fixability — yes.** In the [isolated tests](main.md), changing only the organisation reader restored the list while retention stayed at two. Changing only the integer reader restored retention to seven while the list stayed empty.

## Owner’s confirmation

> These are the 3 heuristics i am trying to use. In that case, decision 2 is 2 separate problems

This clarification applies to the existing ruling. The relationship of each finding to PE-q3 remains open.
